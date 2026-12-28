//! Connexion et inscription directes depuis une application : mêmes comptes et mêmes règles que le site.
use crate::act::{email_ok, username_ok, USERNAME_MSG};
use crate::actions::{fr_auth_error, username_taken};
use crate::app_login::{refuse, session};
use crate::ctx::Ctx;
use crate::locks::get_locks;
use crate::password::validate_password;
use crate::sb::{rest, supabase_fetch, Auth, Opts};
use axum::extract::Extension;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Credentials { email: String, password: String, #[serde(default)] username: String }

fn text(v: &Value, key: &str) -> Option<String> { v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from) }

pub async fn login(Extension(ctx): Extension<Ctx>, Json(c): Json<Credentials>) -> Response {
    let email = c.email.trim().to_lowercase();
    if email.is_empty() || c.password.is_empty() { return refuse(StatusCode::BAD_REQUEST, "Renseigne ton e-mail et ton mot de passe."); }
    let res = supabase_fetch(&ctx, "/auth/v1/token?grant_type=password", Opts::post_anon(json!({ "email": email, "password": c.password }))).await;
    let Some(found) = res.data.clone().filter(|d| res.ok && text(d, "access_token").is_some()) else {
        return refuse(StatusCode::UNAUTHORIZED, &fr_auth_error(res.error.as_deref()));
    };
    if get_locks(&ctx).await.login {
        let id = found.get("user").and_then(|u| text(u, "id")).unwrap_or_default();
        let role = rest(&ctx, &format!("/profiles?id=eq.{id}&select=role"), Opts { auth: Auth::Token(text(&found, "access_token")), ..Default::default() })
            .await.rows::<Value>().first().and_then(|r| text(r, "role"));
        if role.as_deref() != Some("admin") { return refuse(StatusCode::FORBIDDEN, "La connexion est temporairement désactivée."); }
    }
    session(&found).await
}

pub async fn signup(Extension(ctx): Extension<Ctx>, Json(c): Json<Credentials>) -> Response {
    let (email, username) = (c.email.trim().to_lowercase(), c.username.trim().to_string());
    let bad = |m: &str| refuse(StatusCode::BAD_REQUEST, m);
    if get_locks(&ctx).await.signup { return bad("Les inscriptions sont temporairement fermées."); }
    if !email_ok(&email) { return bad("Adresse e-mail invalide."); }
    if !username_ok(&username) { return bad(USERNAME_MSG); }
    if let Some(e) = validate_password(&c.password) { return bad(&e); }
    if username_taken(&ctx, &username).await { return bad("Ce pseudo est déjà pris. Choisis-en un autre."); }
    let res = supabase_fetch(&ctx, "/auth/v1/signup", Opts::post_anon(json!({ "email": email, "password": c.password, "data": { "username": username } }))).await;
    if !res.ok { return bad(&fr_auth_error(res.error.as_deref())); }
    match res.data.filter(|d| text(d, "access_token").is_some()) {
        Some(d) => session(&d).await,
        None => (StatusCode::ACCEPTED, Json(json!({ "message": "Compte créé ! Clique sur le lien reçu par e-mail, puis connecte-toi." }))).into_response(),
    }
}
