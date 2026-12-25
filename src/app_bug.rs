//! POST /api/app/bug : signalement envoyé directement par une application.
use crate::config::{env, site_url, SUPABASE_URL};
use crate::email::{email_layout, esc, send_email};
use crate::sb::Dispatch;
use axum::extract::Extension;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Bug {
    app: String, title: String, description: String, app_version: String,
    #[serde(default)] system: String,
    #[serde(default)] contact: String,
    #[serde(default)] report: String,
}

fn answer(status: StatusCode, message: &str) -> Response { (status, Json(json!({ "message": message }))).into_response() }
fn cut(s: &str, max: usize) -> String { s.trim().chars().take(max).collect() }

pub async fn submit(Extension(ctx): Extension<crate::ctx::Ctx>, Json(b): Json<Bug>) -> Response {
    let Some(app) = crate::data::get_logiciel_by_slug(&b.app) else { return answer(StatusCode::NOT_FOUND, "Application inconnue.") };
    if crate::locks::get_app_locks(&ctx, &app.slug).await.bugs_stable { return answer(StatusCode::FORBIDDEN, "Les rapports de bug sont temporairement désactivés."); }
    let (title, text) = (cut(&b.title, 140), cut(&b.description, 4000));
    if title.chars().count() < 4 || text.chars().count() < 15 { return answer(StatusCode::BAD_REQUEST, "Titre (4 caractères) ou description (15 caractères) trop court."); }
    let Some(key) = env("SUPABASE_SERVICE_ROLE_KEY").filter(|k| !k.is_empty()) else { return answer(StatusCode::SERVICE_UNAVAILABLE, "Envoi non configuré.") };
    let auth = |r: reqwest::RequestBuilder| r.header("apikey", key.as_str()).header("Authorization", format!("Bearer {key}"));
    let table = format!("{}/rest/v1/bug_reports", *SUPABASE_URL);

    // Limite anti-abus : 20 signalements anonymes au plus en 10 minutes, toutes applis confondues.
    let since = (chrono::Utc::now() - chrono::Duration::minutes(10)).format("%Y-%m-%dT%H:%M:%SZ");
    let recent = auth(crate::sb::HTTP.request(reqwest::Method::GET, format!("{table}?select=id&user_id=is.null&created_at=gte.{since}&limit=20"))).dispatch().await;
    let count = match recent { Ok(r) if r.status().is_success() => r.json::<Vec<Value>>().await.map(|v| v.len()).ok(), _ => None };
    match count {
        None => return answer(StatusCode::BAD_GATEWAY, "Envoi impossible pour le moment."),
        Some(n) if n >= 20 => return answer(StatusCode::TOO_MANY_REQUESTS, "Trop de signalements, réessaie dans quelques minutes."),
        _ => {}
    }

    let report = cut(&b.report, 6000);
    let description = if report.is_empty() { text.clone() } else { format!("{text}\n\n--- Rapport de pagination ---\n{report}") };
    let (version, system, contact) = (cut(&b.app_version, 40), cut(&b.system, 120), cut(&b.contact, 200));
    let row = json!({ "user_id": null, "title": title, "description": description, "severity": "normal", "channel": "stable",
        "app": app.slug, "app_version": version, "windows_version": system, "contact": if contact.is_empty() { Value::Null } else { json!(contact) } });
    let sent = auth(crate::sb::HTTP.request(reqwest::Method::POST, table)).header("Prefer", "return=minimal").json(&row).dispatch().await;
    if !sent.is_ok_and(|r| r.status().is_success()) { return answer(StatusCode::BAD_GATEWAY, "Envoi impossible pour le moment."); }

    let body = format!("<p><b>Application :</b> {}<br><b>Version :</b> {}<br><b>Système :</b> {}<br><b>Contact :</b> {}</p><p><b>{}</b></p><p style=\"white-space:pre-wrap\">{}</p><p><a href=\"{}/admin?tab=bugs\">Ouvrir la gestion des bugs</a></p>",
        esc(&app.nom), esc(&version), esc(&system), esc(&contact), esc(&title), esc(&text), site_url());
    for to in crate::privileged::get_staff_emails(&ctx).await {
        send_email(&to, &format!("[{} Bug] {}", app.nom, title), &email_layout("Nouveau rapport de bug", &body), None).await;
    }
    answer(StatusCode::OK, "Bug signalé, merci !")
}
