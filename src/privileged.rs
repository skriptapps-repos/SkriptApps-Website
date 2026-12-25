//! Port de src/lib/privileged.ts
use crate::sb::Dispatch;
use crate::config::{env, SUPABASE_URL};
use crate::ctx::Ctx;
use crate::sb::{supabase_fetch, Opts, HTTP};
use serde_json::json;

pub fn env_admin_emails() -> Vec<String> {
    env("ADMIN_EMAIL").unwrap_or_default().split(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(|e| e.trim().to_string()).filter(|e| e.contains('@')).collect()
}

async fn load_staff(ctx: &Ctx, only_admins: bool) -> Vec<String> {
    let mut list: Vec<String> = vec![];
    let mut add = |e: String| { if !list.contains(&e) { list.push(e); } };
    for e in env_admin_emails() { add(e); }
    if let Some(secret) = env("CRON_SECRET").filter(|s| !s.is_empty()) {
        let r = supabase_fetch(ctx, "/rest/v1/rpc/staff_emails", Opts::post_anon(json!({ "secret": secret, "only_admins": only_admins }))).await;
        if r.ok { for row in r.rows::<serde_json::Value>() { if let Some(e) = row.get("email").and_then(|e| e.as_str()).filter(|e| !e.is_empty()) { add(e.to_string()); } } }
    }
    if let Some(key) = env("SUPABASE_SERVICE_ROLE_KEY").filter(|k| !k.is_empty()) {
        if !SUPABASE_URL.is_empty() {
            let roles = if only_admins { "role=eq.admin" } else { "role=in.(admin,moderator)" };
            if let Ok(res) = HTTP.get(format!("{}/rest/v1/profiles?select=email&{}", *SUPABASE_URL, roles)).header("apikey", key.as_str()).header("Authorization", format!("Bearer {key}")).dispatch().await {
                if res.status().is_success() { if let Ok(rows) = res.json::<Vec<serde_json::Value>>().await { for p in rows { if let Some(e) = p.get("email").and_then(|e| e.as_str()).filter(|e| !e.is_empty()) { add(e.to_string()); } } } }
            }
        }
    }
    list
}
pub async fn get_staff_emails(ctx: &Ctx) -> Vec<String> { load_staff(ctx, false).await }
pub async fn get_admin_emails(ctx: &Ctx) -> Vec<String> { load_staff(ctx, true).await }

