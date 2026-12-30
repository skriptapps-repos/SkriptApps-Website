//! Connexion des applications par code à 6 chiffres : une seule mécanique pour toutes les applis.
use crate::sb::Dispatch;
use crate::act::require_profile;
use crate::config::{env, SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::ctx::Ctx;
use crate::data::get_logiciel_by_slug;
use crate::format::{enc, ms, now_ms};
use crate::ui::{render, Page};
use axum::extract::{Extension, Form, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use maud::html;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Appel Supabase ; `key` est la clé publique ou la clé service_role (jamais envoyée au client).
async fn call(method: reqwest::Method, path: &str, key: &str, body: Option<Value>) -> Option<Value> {
    let mut req = crate::sb::HTTP.request(method, format!("{}{path}", *SUPABASE_URL)).header("apikey", key).header("Authorization", format!("Bearer {key}"));
    if let Some(b) = body { req = req.json(&b); }
    let res = req.dispatch().await.ok()?;
    if !res.status().is_success() { return None; }
    res.json().await.ok()
}

fn service_key() -> Option<String> { env("SUPABASE_SERVICE_ROLE_KEY").filter(|k| !k.is_empty()) }

async fn view(ctx: &Ctx, slug: &str, code: Option<String>, error: Option<&str>) -> Response {
    let Some(app) = get_logiciel_by_slug(slug) else { return (StatusCode::NOT_FOUND, "Application inconnue").into_response() };
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Connecter " (app.nom) } p class="muted" { "Génère un code, puis saisis-le dans l’application." } } }
            section class="ac-card" style="text-align:center" {
                @if let Some(c) = &code {
                    p style="font-size:2.6rem;font-weight:800;letter-spacing:.35em;margin:.4rem 0" { (c) }
                    p class="muted" { "Valable 5 minutes, utilisable une seule fois. Ne le communique à personne." }
                }
                @if let Some(e) = error { p { (e) } }
                form action="/connecter" method="post" {
                    input type="hidden" name="app" value=(slug);
                    button class="btn btn-primary" type="submit" { @if code.is_some() { "Nouveau code" } @else { "Générer un code" } }
                }
            }
        }
    };
    render(ctx, Page::titled("Connecter une application", body)).await
}

pub async fn page(Extension(ctx): Extension<Ctx>, Query(q): Query<HashMap<String, String>>) -> Response {
    let slug = q.get("app").map(String::as_str).unwrap_or("");
    if get_logiciel_by_slug(slug).is_none() { return (StatusCode::NOT_FOUND, "Application inconnue").into_response(); }
    if require_profile(&ctx).await.is_err() {
        return Redirect::to(&format!("/login?next={}", enc(&format!("/connecter?app={slug}")))).into_response();
    }
    view(&ctx, slug, None, None).await
}

#[derive(Deserialize)]
pub struct NewCode { app: String }

pub async fn create(Extension(ctx): Extension<Ctx>, Form(f): Form<NewCode>) -> Response {
    if get_logiciel_by_slug(&f.app).is_none() { return StatusCode::NOT_FOUND.into_response(); }
    let profile = match require_profile(&ctx).await { Ok(p) => p, Err(r) => return r };
    let Some(key) = service_key() else {
        return view(&ctx, &f.app, None, Some("Serveur mal configuré : la variable SUPABASE_SERVICE_ROLE_KEY est absente.")).await;
    };
    let code = call(reqwest::Method::POST, "/rest/v1/rpc/create_app_code", &key, Some(json!({ "p_user": profile.id, "p_app": f.app }))).await
        .and_then(|v| v.as_str().map(String::from));
    let error = code.is_none().then_some("Génération impossible : vérifie que la migration 17 est exécutée dans Supabase et que la clé SUPABASE_SERVICE_ROLE_KEY est valide.");
    view(&ctx, &f.app, code, error).await
}

#[derive(Deserialize)]
pub struct Login { app: String, code: String }

pub(crate) fn refuse(status: StatusCode, message: &str) -> Response { (status, Json(json!({ "error": message }))).into_response() }

pub(crate) async fn session(v: &Value) -> Response {
    // le pseudo du profil (modifiable sur le site), sinon celui choisi à l'inscription
    let path = format!("/profiles?select=username&id=eq.{}", enc(v["user"]["id"].as_str().unwrap_or("")));
    let profile = rest_as(reqwest::Method::GET, &path, v["access_token"].as_str().unwrap_or(""), None).await;
    let username = profile.as_ref().and_then(|p| p[0]["username"].as_str()).or_else(|| v["user"]["user_metadata"]["username"].as_str());
    Json(json!({ "access_token": v["access_token"], "refresh_token": v["refresh_token"], "expires_in": v["expires_in"],
        "user": { "id": v["user"]["id"], "email": v["user"]["email"], "username": username } })).into_response()
}

/// POST /api/app/login { app, code } → session propre à l’application.
pub async fn login(headers: HeaderMap, Json(l): Json<Login>) -> Response {
    let Some(key) = service_key() else { return refuse(StatusCode::SERVICE_UNAVAILABLE, "Connexion non configurée") };
    let ip = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()).and_then(|v| v.split(',').next()).unwrap_or("?").trim();
    let user = call(reqwest::Method::POST, "/rest/v1/rpc/redeem_app_code", &key, Some(json!({ "p_app": l.app, "p_code": l.code, "p_ip": ip }))).await;
    let Some(id) = user.as_ref().and_then(Value::as_str) else { return refuse(StatusCode::UNAUTHORIZED, "Code invalide, expiré ou trop d’essais") };
    // Lien magique généré puis consommé côté serveur : aucun e-mail n’est envoyé.
    let fresh = async {
        let account = call(reqwest::Method::GET, &format!("/auth/v1/admin/users/{}", enc(id)), &key, None).await?;
        let link = call(reqwest::Method::POST, "/auth/v1/admin/generate_link", &key, Some(json!({ "type": "magiclink", "email": account["email"] }))).await?;
        call(reqwest::Method::POST, "/auth/v1/verify", &SUPABASE_ANON_KEY, Some(json!({ "type": "magiclink", "token_hash": link["hashed_token"] }))).await
    };
    match fresh.await { Some(v) => session(&v).await, None => refuse(StatusCode::BAD_GATEWAY, "Connexion impossible, génère un nouveau code") }
}

#[derive(Deserialize)]
pub struct Refresh { refresh_token: String }

/// POST /api/app/refresh { refresh_token } → nouvelle session.
pub async fn refresh(Json(r): Json<Refresh>) -> Response {
    // 401 seulement si Supabase refuse le jeton : une panne passagère ne doit pas déconnecter l'application.
    let sent = crate::sb::HTTP.request(reqwest::Method::POST, format!("{}/auth/v1/token?grant_type=refresh_token", *SUPABASE_URL))
        .header("apikey", SUPABASE_ANON_KEY.as_str()).header("Authorization", format!("Bearer {}", *SUPABASE_ANON_KEY))
        .json(&json!({ "refresh_token": r.refresh_token })).dispatch().await;
    let unavailable = || refuse(StatusCode::SERVICE_UNAVAILABLE, "Service momentanément indisponible");
    let Ok(res) = sent else { return unavailable() };
    if matches!(res.status().as_u16(), 400 | 401 | 403) { return refuse(StatusCode::UNAUTHORIZED, "Session expirée, reconnecte-toi"); }
    if !res.status().is_success() { return unavailable(); }
    match res.json::<Value>().await { Ok(v) => session(&v).await, Err(_) => unavailable() }
}

const SCOPE: &str = "skript-quickdrop";

/// Requête faite avec le jeton de l'utilisateur (ou la clé publique) : les règles RLS décident.
async fn rest_as(method: reqwest::Method, path: &str, token: &str, body: Option<Value>) -> Option<Value> {
    let mut req = crate::sb::HTTP.request(method, format!("{}/rest/v1{path}", *SUPABASE_URL))
        .header("apikey", SUPABASE_ANON_KEY.as_str()).header("Authorization", format!("Bearer {token}")).header("Prefer", "return=representation");
    if let Some(b) = body { req = req.json(&b); }
    let res = req.dispatch().await.ok()?;
    if !res.status().is_success() { return None; }
    res.json().await.ok()
}

fn bearer(h: &HeaderMap) -> &str {
    h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or(&SUPABASE_ANON_KEY)
}

/// Rôle du porteur du jeton. L'identifiant est lu dans le jeton, puis la base vérifie la signature en répondant.
async fn role_of(token: &str) -> Option<String> {
    use base64::Engine;
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(token.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    let id = claims["sub"].as_str().filter(|id| crate::act::is_uuid(id))?;
    let rows = rest_as(reqwest::Method::GET, &format!("/profiles?select=role&id=eq.{id}"), token, None).await?;
    rows[0]["role"].as_str().map(String::from)
}

/// GET /api/app/status/:slug : fonctions bloquées, avertissements et annonces d'une application.
/// Les lectures utilisent la clé publique (un jeton expiré ne doit rien masquer) ; le jeton ne sert qu'à connaître le rôle.
pub async fn app_status(Path(slug): Path<String>, headers: HeaderMap) -> Response {
    // le slug est validé avant d'entrer dans les requêtes
    if get_logiciel_by_slug(&slug).is_none() { return refuse(StatusCode::NOT_FOUND, "Application inconnue"); }
    let prefix = crate::locks::app_lock_key(&slug, "");
    let locks_q = format!("/site_settings?select=key&enabled=eq.true&key=like.{prefix}feat_*");
    let warnings_q = format!("/site_warnings?select=id,scope,title,description,level,starts_at,ends_at&scope=in.(site,{slug})&order=created_at.desc&limit=50");
    let news_q = format!("/announcements?select=id,scope,audience,title,message,level,starts_at,ends_at&scope=in.(all,{slug})&order=created_at.desc&limit=50");
    let anon: &str = &SUPABASE_ANON_KEY;
    let token = bearer(&headers);
    let (locks, warnings, news, role) = tokio::join!(
        rest_as(reqwest::Method::GET, &locks_q, anon, None),
        rest_as(reqwest::Method::GET, &warnings_q, anon, None),
        rest_as(reqwest::Method::GET, &news_q, anon, None),
        async { if token == anon { None } else { role_of(token).await } },
    );
    // en cas d'échec, mieux vaut une erreur qu'une fausse réponse « rien n'est bloqué »
    let (Some(Value::Array(locks)), Some(Value::Array(warnings)), Some(Value::Array(news))) = (locks, warnings, news) else {
        return refuse(StatusCode::BAD_GATEWAY, "Lecture impossible");
    };
    let now = now_ms();
    let active = |v: &Value| ms(v["starts_at"].as_str().unwrap_or("")) <= now && ms(v["ends_at"].as_str().unwrap_or("")) > now;
    let locked: Vec<&str> = locks.iter().filter_map(|l| l["key"].as_str()?.strip_prefix(prefix.as_str())).collect();
    let warnings: Vec<&Value> = warnings.iter().filter(|w| active(w)).collect();
    // une annonce réservée à un rôle ne part qu'à ce rôle et aux rôles au-dessus
    let admin = role.as_deref() == Some("admin");
    let news: Vec<&Value> = news.iter().filter(|a| active(a) && crate::announcements::audience_allows(a["audience"].as_str().unwrap_or(""), role.as_deref())).collect();
    Json(json!({ "app": slug, "locked_features": locked, "warnings": warnings, "announcements": news, "admin": admin })).into_response()
}

/// GET /api/app/warnings : avertissements de QuickDrop ; `admin` indique si le jeton est celui d'un admin.
pub async fn warnings(headers: HeaderMap) -> Response {
    let token = bearer(&headers);
    let list = rest_as(reqwest::Method::GET, &format!("/site_warnings?select=id,title,description,level,starts_at,ends_at&scope=eq.{SCOPE}&order=created_at.desc&limit=50"), token, None).await;
    let admin = rest_as(reqwest::Method::POST, "/rpc/is_admin", token, Some(json!({}))).await == Some(Value::Bool(true));
    match list { Some(l) => Json(json!({ "warnings": l, "admin": admin })).into_response(), None => refuse(StatusCode::BAD_GATEWAY, "Lecture impossible") }
}

#[derive(Deserialize)]
pub struct WarningChange { #[serde(default)] delete: Option<String>, #[serde(default)] id: Option<String>, #[serde(default)] title: String, #[serde(default)] description: String, #[serde(default)] level: String, #[serde(default)] ends_at: String }

/// POST /api/app/warnings : publier, modifier ou supprimer (admin uniquement, imposé par Supabase).
pub async fn change_warning(headers: HeaderMap, Json(w): Json<WarningChange>) -> Response {
    let token = bearer(&headers);
    let done = if let Some(id) = &w.delete {
        rest_as(reqwest::Method::DELETE, &format!("/site_warnings?scope=eq.{SCOPE}&id=eq.{}", enc(id)), token, None).await
    } else {
        let row = json!({ "scope": SCOPE, "title": w.title, "description": w.description, "level": w.level, "ends_at": w.ends_at });
        match &w.id {
            Some(id) => rest_as(reqwest::Method::PATCH, &format!("/site_warnings?scope=eq.{SCOPE}&id=eq.{}", enc(id)), token, Some(row)).await,
            None => rest_as(reqwest::Method::POST, "/site_warnings", token, Some(row)).await,
        }
    };
    match done.and_then(|v| v.as_array().map(|a| !a.is_empty())) {
        Some(true) => Json(json!({ "ok": true })).into_response(),
        _ => refuse(StatusCode::FORBIDDEN, "Refusé : compte admin requis et champs valides"),
    }
}

/// POST /api/app/online : relais vers la fonction Supabase, qui applique toutes les limites.
pub async fn online(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let stats = body["action"] == "stats";
    let res = crate::sb::HTTP.post(format!("{}/rest/v1/rpc/{}", *SUPABASE_URL, if stats { "qd_stats" } else { "qd_online" }))
        .header("apikey", SUPABASE_ANON_KEY.as_str()).header("Authorization", format!("Bearer {}", bearer(&headers)))
        .json(&if stats { json!({}) } else { json!({ "p": body }) }).dispatch().await;
    let Ok(res) = res else { return refuse(StatusCode::BAD_GATEWAY, "Service injoignable") };
    let ok = res.status().is_success();
    let data: Value = res.json().await.unwrap_or_default();
    if ok { Json(data).into_response() } else { refuse(StatusCode::BAD_REQUEST, data["message"].as_str().unwrap_or("Refusé")) }
}

/// GET /api/app/turn : identifiants de relais temporaires, seulement pendant un transfert accepté.
pub async fn turn(headers: HeaderMap) -> Response {
    // Sans clé TURN, l'app se rabat sur la liaison directe (STUN public) : on répond tout de suite
    let (Some(id), Some(secret)) = (env("TURN_KEY_ID"), env("TURN_KEY_API_TOKEN")) else { return refuse(StatusCode::NOT_FOUND, "Relais non configuré") };
    let device = headers.get("x-device").and_then(|v| v.to_str().ok()).unwrap_or("");
    let state = rest_as(reqwest::Method::POST, "/rpc/qd_online", bearer(&headers), Some(json!({ "p": { "action": "sync", "device": device } }))).await;
    let active = state.as_ref().and_then(|s| s["transfers"].as_array()).is_some_and(|l| l.iter().any(|t| matches!(t["status"].as_str(), Some("accepted" | "offered"))));
    if !active { return refuse(StatusCode::FORBIDDEN, "Relais indisponible") }
    let res = crate::sb::HTTP.post(format!("https://rtc.live.cloudflare.com/v1/turn/keys/{id}/credentials/generate-ice-servers"))
        .bearer_auth(secret).json(&json!({ "ttl": 3600 })).dispatch().await;
    match res { Ok(r) if r.status().is_success() => Json(r.json::<Value>().await.unwrap_or_default()).into_response(), _ => refuse(StatusCode::BAD_GATEWAY, "Relais indisponible") }
}
