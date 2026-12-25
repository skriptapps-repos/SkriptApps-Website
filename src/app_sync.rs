//! Transfert d'un cours entre les appareils d'un même compte, via Supabase Storage.
//! Tout est fait avec le jeton de l'utilisateur : les règles RLS de la migration décident.
use crate::config::{SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::sb::Dispatch;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX: usize = 20 * 1024 * 1024;

pub(crate) fn refuse(status: StatusCode, message: &str) -> Response { (status, Json(json!({ "error": message }))).into_response() }
pub(crate) fn failed() -> Response { refuse(StatusCode::BAD_GATEWAY, "Synchronisation impossible pour le moment") }

pub(crate) fn token(h: &HeaderMap) -> Result<String, Response> {
    h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(String::from)
        .ok_or_else(|| refuse(StatusCode::UNAUTHORIZED, "Connecte-toi d’abord"))
}

pub(crate) fn request(method: reqwest::Method, path: &str, token: &str) -> reqwest::RequestBuilder {
    crate::sb::HTTP.request(method, format!("{}{path}", *SUPABASE_URL))
        .header("apikey", SUPABASE_ANON_KEY.as_str()).header("Authorization", format!("Bearer {token}"))
}

/// Ligne du transfert, visible seulement par son propriétaire.
async fn row(id: &str, token: &str) -> Result<Value, Response> {
    if id.len() != 36 || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') { return Err(refuse(StatusCode::BAD_REQUEST, "Identifiant invalide")); }
    let res = request(reqwest::Method::GET, &format!("/rest/v1/device_transfers?select=id,name,path&id=eq.{id}"), token).dispatch().await.map_err(|_| failed())?;
    if !res.status().is_success() { return Err(failed()); }
    res.json::<Vec<Value>>().await.map_err(|_| failed())?.pop().ok_or_else(|| refuse(StatusCode::NOT_FOUND, "Transfert introuvable"))
}

/// GET /api/app/sync : transferts en attente.
pub async fn list(headers: HeaderMap) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let res = request(reqwest::Method::GET, "/rest/v1/device_transfers?select=id,name,size,created_at&order=created_at.desc", &token).dispatch().await;
    match res {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.map(|v| Json(v).into_response()).unwrap_or_else(|_| failed()),
        _ => failed(),
    }
}

/// POST /api/app/sync?name=… (corps : le fichier).
pub async fn send(headers: HeaderMap, Query(q): Query<HashMap<String, String>>, body: Bytes) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    if body.is_empty() || body.len() > MAX { return refuse(StatusCode::PAYLOAD_TOO_LARGE, "20 Mo maximum"); }
    // un cours est du JSON : tout autre contenu est refusé
    if serde_json::from_slice::<Value>(&body).is_err() { return refuse(StatusCode::BAD_REQUEST, "Ce fichier n’est pas un cours"); }
    let name: String = q.get("name").map(String::as_str).unwrap_or("cours").chars().take(120).collect();
    let size = body.len();
    // la ligne d'abord : la base refuse au-delà de 5 transferts en attente
    let made = request(reqwest::Method::POST, "/rest/v1/device_transfers", &token).header("Prefer", "return=representation")
        .json(&json!({ "name": name, "size": size })).dispatch().await;
    let Ok(made) = made else { return failed() };
    if !made.status().is_success() { return refuse(StatusCode::CONFLICT, "Envoi refusé : 5 transferts en attente au maximum"); }
    let Some(created) = made.json::<Vec<Value>>().await.ok().and_then(|mut v| v.pop()) else { return failed() };
    let (id, path) = (created["id"].as_str().unwrap_or(""), created["path"].as_str().unwrap_or(""));
    let stored = request(reqwest::Method::POST, &format!("/storage/v1/object/course-sync/{path}"), &token)
        .header("Content-Type", "application/octet-stream").body(body.to_vec()).dispatch().await;
    if !stored.is_ok_and(|r| r.status().is_success()) {
        let _ = request(reqwest::Method::DELETE, &format!("/rest/v1/device_transfers?id=eq.{id}"), &token).dispatch().await;
        return failed();
    }
    Json(json!({ "id": id })).into_response()
}

/// GET /api/app/sync/:id : le fichier. Rien n'est supprimé ici.
pub async fn fetch(headers: HeaderMap, Path(id): Path<String>) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let found = match row(&id, &token).await { Ok(v) => v, Err(r) => return r };
    let path = found["path"].as_str().unwrap_or("");
    let res = request(reqwest::Method::GET, &format!("/storage/v1/object/authenticated/course-sync/{path}"), &token).dispatch().await;
    match res {
        Ok(r) if r.status().is_success() => r.text().await.map(|t| ([("content-type", "application/json; charset=utf-8")], t).into_response()).unwrap_or_else(|_| failed()),
        _ => failed(),
    }
}

/// DELETE /api/app/sync/:id : appelé par l'application une fois le fichier bien enregistré.
pub async fn remove(headers: HeaderMap, Path(id): Path<String>) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let found = match row(&id, &token).await { Ok(v) => v, Err(r) => return r };
    let path = found["path"].as_str().unwrap_or("");
    let gone = request(reqwest::Method::DELETE, &format!("/storage/v1/object/course-sync/{path}"), &token).dispatch().await;
    if !gone.is_ok_and(|r| r.status().is_success()) { return failed(); }
    let res = request(reqwest::Method::DELETE, &format!("/rest/v1/device_transfers?id=eq.{id}"), &token).dispatch().await;
    if res.is_ok_and(|r| r.status().is_success()) { StatusCode::NO_CONTENT.into_response() } else { failed() }
}
