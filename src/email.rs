//! Port de src/lib/email.ts (Resend : /emails et /emails/batch)
use crate::sb::Dispatch;
use crate::config::{env, site_url};
use crate::sb::HTTP;
use serde_json::{json, Value};

pub fn esc(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn from() -> String { env("RESEND_FROM").unwrap_or_else(|| "Skript Apps <onboarding@resend.dev>".to_string()) }

pub fn email_layout(title: &str, body_html: &str) -> String {
    format!("<!doctype html><html lang=\"fr\"><body style=\"margin:0;background:#f4f4f7;padding:24px;font-family:Segoe UI,Arial,sans-serif;color:#1f2937\">\n  <div style=\"max-width:560px;margin:auto;background:#ffffff;border-radius:14px;padding:28px;border:1px solid #e5e7eb\">\n    <h2 style=\"margin:0 0 16px;font-size:20px;color:#7c3aed\">{}</h2>\n    {}\n    <p style=\"margin:24px 0 0;font-size:12px;color:#9ca3af\">Skript Apps · {}</p>\n  </div></body></html>", esc(title), body_html, esc(&site_url()))
}

pub struct Mail { pub ok: bool, pub error: Option<String> }
impl Mail { pub fn err(&self) -> &str { self.error.as_deref().unwrap_or("") } }

pub async fn send_email(to: &str, subject: &str, html: &str, reply_to: Option<&str>) -> Mail {
    let Some(key) = env("RESEND_API_KEY").filter(|k| !k.is_empty()) else { return Mail { ok: false, error: Some("RESEND_API_KEY manquante".into()) } };
    if to.is_empty() { return Mail { ok: false, error: Some("Destinataire manquant".into()) }; }
    let mut body = json!({ "from": from(), "to": [to], "subject": subject, "html": html });
    if let Some(r) = reply_to.filter(|r| !r.is_empty()) { body["reply_to"] = json!(r); }
    match HTTP.post("https://api.resend.com/emails").header("Authorization", format!("Bearer {key}")).header("Content-Type", "application/json").body(body.to_string()).dispatch().await {
        Ok(res) => { if res.status().is_success() { Mail { ok: true, error: None } } else { let s = res.status().as_u16(); Mail { ok: false, error: Some(format!("Resend {s}: {}", res.text().await.unwrap_or_default())) } } }
        Err(e) => Mail { ok: false, error: Some(e.to_string()) },
    }
}

pub struct Batch { pub ok: bool, pub sent: usize, pub error: Option<String> }

/// Envoi groupé : 100 destinataires par appel, un e-mail individuel par destinataire
pub async fn send_batch_email(recipients: &[String], subject: &str, html: &str) -> Batch {
    let Some(key) = env("RESEND_API_KEY").filter(|k| !k.is_empty()) else { return Batch { ok: false, sent: 0, error: Some("RESEND_API_KEY manquante".into()) } };
    let mut list: Vec<&String> = vec![];
    for r in recipients { if !r.is_empty() && !list.contains(&r) { list.push(r); } }
    if list.is_empty() { return Batch { ok: true, sent: 0, error: None }; }
    let mut sent = 0;
    for chunk in list.chunks(100) {
        let body: Vec<Value> = chunk.iter().map(|to| json!({ "from": from(), "to": [to], "subject": subject, "html": html })).collect();
        match HTTP.post("https://api.resend.com/emails/batch").header("Authorization", format!("Bearer {key}")).header("Content-Type", "application/json").body(Value::Array(body).to_string()).dispatch().await {
            Ok(res) => { if !res.status().is_success() { let s = res.status().as_u16(); return Batch { ok: false, sent, error: Some(format!("Resend {s}: {}", res.text().await.unwrap_or_default())) }; } sent += chunk.len(); }
            Err(e) => return Batch { ok: false, sent, error: Some(e.to_string()) },
        }
    }
    Batch { ok: true, sent, error: None }
}

