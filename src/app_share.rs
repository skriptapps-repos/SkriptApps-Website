//! Envoi d'un cours à un ami. Les droits (amitié, bannissement, limites) sont vérifiés par la migration 22.
use crate::app_sync::{failed, refuse, request, token, MAX};
use crate::sb::Dispatch;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;

fn uuid(s: &str) -> bool { s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') }

async fn json_of(req: reqwest::RequestBuilder) -> Option<Value> {
    let r = req.dispatch().await.ok()?;
    if !r.status().is_success() { return None; }
    r.json().await.ok()
}

pub async fn friends(headers: HeaderMap) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    json_of(request(Method::POST, "/rest/v1/rpc/my_friends", &token).json(&json!({}))).await.map(|v| Json(v).into_response()).unwrap_or_else(|| failed())
}

/// Cours reçus, avec le nom de l'expéditeur.
pub async fn inbox(headers: HeaderMap) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let Some(me) = json_of(request(Method::GET, "/auth/v1/user", &token)).await.and_then(|u| u["id"].as_str().map(String::from)) else { return failed() };
    let Some(mut list) = json_of(request(Method::GET, &format!("/rest/v1/course_transfers?select=id,name,sender_id&recipient_id=eq.{me}&order=created_at.desc&limit=50"), &token)).await else { return failed() };
    let friends = json_of(request(Method::POST, "/rest/v1/rpc/my_friends", &token).json(&json!({}))).await.unwrap_or_default();
    for item in list.as_array_mut().into_iter().flatten() {
        let from = friends.as_array().and_then(|f| f.iter().find(|x| x["id"] == item["sender_id"])).map(|x| x["username"].clone());
        item["from"] = from.unwrap_or_else(|| json!("un ancien ami"));
    }
    Json(list).into_response()
}

pub async fn send(headers: HeaderMap, Query(q): Query<HashMap<String, String>>, body: Bytes) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    if body.is_empty() || body.len() > MAX { return refuse(StatusCode::PAYLOAD_TOO_LARGE, "20 Mo maximum"); }
    if serde_json::from_slice::<Value>(&body).is_err() { return refuse(StatusCode::BAD_REQUEST, "Ce fichier n’est pas un cours"); }
    let to = q.get("to").map(String::as_str).unwrap_or("");
    if !uuid(to) { return refuse(StatusCode::BAD_REQUEST, "Destinataire invalide"); }
    let name: String = q.get("name").map(String::as_str).unwrap_or("cours").chars().take(120).collect();
    let made = json_of(request(Method::POST, "/rest/v1/course_transfers", &token).header("Prefer", "return=representation")
        .json(&json!({ "recipient_id": to, "name": name, "size": body.len() }))).await.and_then(|v| v.get(0).cloned());
    let Some(row) = made else { return refuse(StatusCode::FORBIDDEN, "Envoi refusé : il faut être amis, et 5 envois en attente au maximum") };
    let stored = request(Method::POST, &format!("/storage/v1/object/course-transfers/{}", row["path"].as_str().unwrap_or("")), &token)
        .header("Content-Type", "application/octet-stream").body(body.to_vec()).dispatch().await;
    if !stored.is_ok_and(|r| r.status().is_success()) {
        let _ = request(Method::DELETE, &format!("/rest/v1/course_transfers?id=eq.{}", row["id"].as_str().unwrap_or("")), &token).dispatch().await;
        return failed();
    }
    Json(json!({ "id": row["id"] })).into_response()
}

async fn path_of(id: &str, token: &str) -> Option<String> {
    if !uuid(id) { return None; }
    json_of(request(Method::GET, &format!("/rest/v1/course_transfers?select=path&id=eq.{id}"), token)).await?[0]["path"].as_str().map(String::from)
}

pub async fn fetch(headers: HeaderMap, Path(id): Path<String>) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let Some(path) = path_of(&id, &token).await else { return refuse(StatusCode::NOT_FOUND, "Envoi introuvable") };
    match request(Method::GET, &format!("/storage/v1/object/authenticated/course-transfers/{path}"), &token).dispatch().await {
        Ok(r) if r.status().is_success() => r.text().await.map(|t| t.into_response()).unwrap_or_else(|_| failed()),
        _ => failed(),
    }
}

pub async fn remove(headers: HeaderMap, Path(id): Path<String>) -> Response {
    let token = match token(&headers) { Ok(t) => t, Err(r) => return r };
    let Some(path) = path_of(&id, &token).await else { return refuse(StatusCode::NOT_FOUND, "Envoi introuvable") };
    let gone = request(Method::DELETE, &format!("/storage/v1/object/course-transfers/{path}"), &token).dispatch().await;
    if !gone.is_ok_and(|r| r.status().is_success()) { return failed(); }
    let res = request(Method::DELETE, &format!("/rest/v1/course_transfers?id=eq.{id}"), &token).dispatch().await;
    if res.is_ok_and(|r| r.status().is_success()) { StatusCode::NO_CONTENT.into_response() } else { failed() }
}
