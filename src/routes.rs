//! Table des routes + middleware de session (équivalent de src/middleware.ts) + endpoints API
use crate::config::{ACCESS_COOKIE, REFRESH_COOKIE, SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::ctx::Ctx;
use crate::format::enc;
use crate::pages::{account, admin, auth, content, public, social};
use crate::pages::common::Q;
use crate::{actions as a1, actions2 as a2};
use crate::sb::{get_session, is_token_fresh, refresh_session, rest, supabase_fetch, Auth, Opts};
use crate::ui;
use axum::extract::{Extension, Path, Query, Request};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{from_fn, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;

fn cookie_value(header_value: &str, name: &str) -> Option<String> {
    header_value.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string()).filter(|v| !v.is_empty())
}

/// 1) Rafraîchit la session Supabase avant le rendu  2) mémorise le chemin demandé (x-pathname)
async fn session_layer(mut req: Request, next: Next) -> Response {
    let ctx = Ctx::default();
    let cookies = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let access = cookie_value(&cookies, ACCESS_COOKIE);
    let refresh = cookie_value(&cookies, REFRESH_COOKIE);
    ctx.with(|i| { i.path = req.uri().path().to_string(); i.access = access.clone(); i.refresh = refresh.clone(); });

    if let Some(r) = refresh.as_deref() {
        let configured = !SUPABASE_URL.is_empty() && !SUPABASE_ANON_KEY.is_empty();
        let fresh = access.as_deref().map(|a| is_token_fresh(a, 60_000)).unwrap_or(false);
        if configured && !fresh {
            match refresh_session(r).await {
                Some(s) => ctx.set_session(&s.access_token, &s.refresh_token, s.expires_in),
                None => ctx.clear_session(),
            }
        }
    }
    req.extensions_mut().insert(ctx.clone());
    let mut res = next.run(req).await;
    for c in ctx.with(|i| i.set_cookies.clone()) {
        if let Ok(v) = HeaderValue::from_str(&c) { res.headers_mut().append(header::SET_COOKIE, v); }
    }
    res
}

// ---------------------------------------------------------------- pages
async fn home(Extension(ctx): Extension<Ctx>) -> Response { public::home(&ctx).await }
async fn apps_catalog(Extension(ctx): Extension<Ctx>) -> Response { public::apps_catalog(&ctx).await }
async fn presentation(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::presentation(&ctx, &slug).await }
async fn latest(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::latest(&ctx, &slug).await }
async fn download(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::download(&ctx, &slug).await }
async fn archives(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::archives(&ctx, &slug).await }
async fn app_changelogs(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::app_changelogs(&ctx, &slug).await }
async fn app_help(Extension(ctx): Extension<Ctx>, Path(slug): Path<String>) -> Response { public::app_help(&ctx, &slug).await }
async fn fallback(Extension(ctx): Extension<Ctx>) -> Response { ui::not_found(&ctx).await }

// ---------------------------------------------------------------- feuilles de style (src/styles/*.css, servies telles quelles)
async fn asset(Path(file): Path<String>) -> Response {
    let css = match file.as_str() {
        "app-ui.css" => include_str!("styles/app-ui.css"),
        "site.css" => include_str!("styles/site.css"),
        "account.css" => include_str!("styles/account.css"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], css).into_response()
}

// ---------------------------------------------------------------- API
/// POST /api/auth/session : ouvre la session à partir des jetons du lien « mot de passe oublié »
async fn api_session(Extension(ctx): Extension<Ctx>, body: axum::body::Bytes) -> Response {
    let bad = |s: StatusCode| (s, Json(json!({ "ok": false }))).into_response();
    let Ok(b) = serde_json::from_slice::<Value>(&body) else { return bad(StatusCode::BAD_REQUEST) };
    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(String::from);
    let (Some(access), Some(refresh)) = (s("access_token"), s("refresh_token")) else { return bad(StatusCode::BAD_REQUEST) };
    let expires = b.get("expires_in").and_then(|v| v.as_i64()).unwrap_or(3600);
    let check = supabase_fetch(&ctx, "/auth/v1/user", Opts { auth: Auth::Token(Some(access.clone())), ..Default::default() }).await;
    let valid = check.ok && check.data.as_ref().and_then(|d| d.get("id")).and_then(|v| v.as_str()).map(|v| !v.is_empty()).unwrap_or(false);
    if !valid { return bad(StatusCode::UNAUTHORIZED); }
    ctx.set_session(&access, &refresh, expires);
    Json(json!({ "ok": true })).into_response()
}

/// GET /api/keep-alive (Cron Vercel) : Authorization: Bearer <CRON_SECRET>
async fn keep_alive(Extension(ctx): Extension<Ctx>, req: Request) -> Response {
    let secret = crate::config::env("CRON_SECRET").filter(|s| !s.is_empty());
    let auth = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).map(String::from);
    match (&secret, &auth) {
        (Some(s), Some(a)) if *a == format!("Bearer {s}") => {}
        _ => return (StatusCode::UNAUTHORIZED, Json(json!({ "ok": false, "error": "Non autorisé" }))).into_response(),
    }
    let res = rest(&ctx, "/news?select=id&limit=1", Opts::anon()).await;
    let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
    let code = if res.ok { StatusCode::OK } else { StatusCode::BAD_GATEWAY };
    (code, Json(json!({ "ok": res.ok, "status": res.status, "error": res.error, "at": at }))).into_response()
}

/// GET /api/version/:app : dernière version stable publiée, lue par les applications
async fn app_version(Extension(ctx): Extension<Ctx>, Path(app): Path<String>) -> Response {
    let path = format!("/changelogs?app=eq.{}&channel=eq.stable&is_published=eq.true&order=published_at.desc&limit=1&select=version", enc(&app));
    let res = rest(&ctx, &path, Opts::anon()).await;
    let version = res.data.as_ref().and_then(|d| d[0]["version"].as_str()).map(String::from);
    let code = if res.ok { StatusCode::OK } else { StatusCode::BAD_GATEWAY };
    (code, [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!({ "version": version }))).into_response()
}

/// GET /auth/confirm?token_hash=...&type=recovery|signup|email
async fn auth_confirm(Extension(ctx): Extension<Ctx>, Query(q): Query<HashMap<String, String>>) -> Response {
    let token_hash = q.get("token_hash").cloned().unwrap_or_default();
    let typ = q.get("type").cloned().unwrap_or_default();
    if token_hash.is_empty() || !(typ == "recovery" || typ == "signup" || typ == "email") {
        return Redirect::temporary(&format!("/login?error={}", enc("Lien invalide."))).into_response();
    }
    let res = supabase_fetch(&ctx, "/auth/v1/verify", Opts::post_anon(json!({ "type": typ, "token_hash": token_hash }))).await;
    let sess = res.data.as_ref().filter(|_| res.ok);
    let tok = |k: &str| sess.and_then(|d| d.get(k)).and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(String::from);
    let (Some(access), Some(refresh)) = (tok("access_token"), tok("refresh_token")) else {
        return Redirect::temporary(&format!("/forgot-password?error={}", enc("Lien expiré ou déjà utilisé. Redemande un e-mail."))).into_response();
    };
    let expires = sess.and_then(|d| d.get("expires_in")).and_then(|v| v.as_i64()).unwrap_or(3600);
    ctx.set_session(&access, &refresh, expires);
    let to = if typ == "recovery" { "/reset-password".to_string() } else { format!("/dashboard?ok={}", enc("E-mail confirmé, bienvenue !")) };
    Redirect::temporary(&to).into_response()
}

/// POST /actions/logout (logoutAction)
async fn logout(Extension(ctx): Extension<Ctx>) -> Response {
    if let Some(token) = get_session(&ctx).await {
        supabase_fetch(&ctx, "/auth/v1/logout", Opts { method: Some("POST"), auth: Auth::Token(Some(token)), ..Default::default() }).await;
    }
    ctx.clear_session();
    Redirect::to(&format!("/login?ok={}", enc("Tu es déconnecté."))).into_response()
}


macro_rules! page_q { ($name:ident, $f:path) => { async fn $name(Extension(ctx): Extension<Ctx>, Query(q): Query<Q>) -> Response { $f(&ctx, &q).await } }; }
page_q!(p_login, auth::login); page_q!(p_forgot, auth::forgot_password); page_q!(p_reset, auth::reset_password);
page_q!(p_dashboard, account::dashboard); page_q!(p_settings, account::settings); page_q!(p_friends, account::friends);
page_q!(p_beta, account::beta); page_q!(p_appeal, account::appeal);
page_q!(p_news, content::news); page_q!(p_changelogs, content::changelogs); page_q!(p_roadmap, content::roadmap); page_q!(p_help, content::help); page_q!(p_bug, content::bug);
page_q!(p_admin, admin::admin);
async fn p_help_thread(Extension(ctx): Extension<Ctx>, Path(id): Path<String>, Query(q): Query<Q>) -> Response { social::help_thread(&ctx, &id, &q).await }
async fn p_profile(Extension(ctx): Extension<Ctx>, Path(u): Path<String>, Query(q): Query<Q>) -> Response { social::public_profile(&ctx, &u, &q).await }

pub fn router() -> Router {
    Router::new()
        .route("/", get(home)).route("/apps", get(apps_catalog))
        .route("/assets/:file", get(asset))
        .route("/api/auth/session", post(api_session))
        .route("/api/keep-alive", get(keep_alive))
        .route("/api/version/:app", get(app_version))
        .route("/connecter", get(crate::app_login::page).post(crate::app_login::create))
        .route("/api/app/status/:slug", get(crate::app_login::app_status))
        .route("/api/app/login", post(crate::app_login::login))
        .route("/api/app/refresh", post(crate::app_login::refresh))
        .route("/api/app/bug", post(crate::app_bug::submit))
        .route("/api/app/password", post(crate::app_password::login))
        .route("/api/app/signup", post(crate::app_password::signup))
        .route("/api/app/sync", get(crate::app_sync::list).post(crate::app_sync::send).layer(axum::extract::DefaultBodyLimit::max(crate::app_sync::MAX)))
        .route("/api/app/sync/:id", get(crate::app_sync::fetch).delete(crate::app_sync::remove))
        .route("/api/app/friends", get(crate::app_share::friends))
        .route("/api/app/transfers", get(crate::app_share::inbox).post(crate::app_share::send).layer(axum::extract::DefaultBodyLimit::max(crate::app_sync::MAX)))
        .route("/api/app/transfers/:id", get(crate::app_share::fetch).delete(crate::app_share::remove))
        .route("/api/app/online", post(crate::app_login::online))
        .route("/api/app/turn", get(crate::app_login::turn))
        .route("/api/app/warnings", get(crate::app_login::warnings).post(crate::app_login::change_warning))
        .route("/auth/confirm", get(auth_confirm))
        .route("/actions/logout", post(logout))
        .route("/login", get(p_login)).route("/forgot-password", get(p_forgot)).route("/reset-password", get(p_reset))
        .route("/dashboard", get(p_dashboard)).route("/settings", get(p_settings)).route("/friends", get(p_friends))
        .route("/beta", get(p_beta)).route("/appeal", get(p_appeal)).route("/admin", get(p_admin))
        .route("/changelogs", get(p_changelogs)).route("/news", get(p_news)).route("/roadmap", get(p_roadmap))
        .route("/help", get(p_help)).route("/help/:id", get(p_help_thread)).route("/bug", get(p_bug)).route("/u/:username", get(p_profile))
        .route("/actions/login", post(a1::login))
        .route("/actions/signup", post(a1::signup))
        .route("/actions/request-password-reset", post(a1::request_password_reset))
        .route("/actions/reset-password", post(a1::reset_password))
        .route("/actions/change-password", post(a1::change_password))
        .route("/actions/update-profile", post(a1::update_profile))
        .route("/actions/update-privacy", post(a1::update_privacy))
        .route("/actions/update-notifications", post(a1::update_notifications))
        .route("/actions/equip-badge", post(a1::equip_badge))
        .route("/actions/apply-beta", post(a1::apply_beta))
        .route("/actions/review-beta-application", post(a1::review_beta_application))
        .route("/actions/revoke-beta", post(a1::revoke_beta))
        .route("/actions/update-role", post(a1::update_role))
        .route("/actions/set-badges", post(a1::set_badges))
        .route("/actions/ban-user", post(a1::ban_user))
        .route("/actions/unban-user", post(a1::unban_user))
        .route("/actions/delete-account", post(a1::delete_account))
        .route("/actions/admin-update-profile", post(a1::admin_update_profile))
        .route("/actions/submit-appeal", post(a1::submit_appeal))
        .route("/actions/handle-appeal", post(a1::handle_appeal))
        .route("/actions/toggle-pin-idea", post(a1::toggle_pin_idea))
        .route("/actions/submit-bug-report", post(a1::submit_bug_report))
        .route("/actions/update-bug", post(a1::update_bug))
        .route("/actions/delete-bug", post(a1::delete_bug))
        .route("/actions/create-changelog", post(a1::create_changelog))
        .route("/actions/update-changelog", post(a1::update_changelog))
        .route("/actions/delete-changelog", post(a1::delete_changelog))
        .route("/actions/create-news", post(a1::create_news))
        .route("/actions/update-news", post(a1::update_news))
        .route("/actions/delete-news", post(a1::delete_news))
        .route("/actions/create-feature-request", post(a1::create_feature_request))
        .route("/actions/update-feature-status", post(a1::update_feature_status))
        .route("/actions/delete-feature-request", post(a1::delete_feature_request))
        .route("/actions/save-idea-note", post(a1::save_idea_note))
        .route("/actions/save-locks", post(a1::save_locks))
        .route("/actions/save-app-config", post(a1::save_app_config))
        .route("/actions/create-announcement", post(a1::create_announcement))
        .route("/actions/update-announcement", post(a1::update_announcement))
        .route("/actions/delete-announcement", post(a1::delete_announcement))
        .route("/actions/create-warning", post(a1::create_warning))
        .route("/actions/update-warning", post(a1::update_warning))
        .route("/actions/delete-warning", post(a1::delete_warning))
        .route("/actions/toggle-news-heart", post(a2::toggle_news_heart))
        .route("/actions/vote-feature", post(a2::vote_feature))
        .route("/actions/send-friend-request", post(a2::send_friend_request))
        .route("/actions/send-friend-request-by-name", post(a2::send_friend_request_by_name))
        .route("/actions/respond-friend-request", post(a2::respond_friend_request))
        .route("/actions/remove-friend", post(a2::remove_friend))
        .route("/actions/create-help-post", post(a2::create_help_post))
        .route("/actions/add-help-comment", post(a2::add_help_comment))
        .route("/actions/mark-solution", post(a2::mark_solution))
        .route("/actions/set-help-status", post(a2::set_help_status))
        .route("/actions/delete-help-post", post(a2::delete_help_post))
        .route("/actions/delete-help-comment", post(a2::delete_help_comment))
        .route("/actions/toggle-help-heart", post(a2::toggle_help_heart))
        .route("/actions/submit-report", post(a2::submit_report))
        .route("/actions/update-report", post(a2::update_report))
        .route("/actions/delete-reported-content", post(a2::delete_reported_content))
        .route("/:slug", get(presentation))
        .route("/:slug/latest", get(latest))
        .route("/:slug/download", get(download))
        .route("/:slug/archives", get(archives))
        .route("/:slug/changelogs", get(app_changelogs))
        .route("/:slug/aide", get(app_help))
        .fallback(fallback)
        .layer(from_fn(session_layer))
}
