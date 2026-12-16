//! Port de src/lib/users.ts
use crate::ctx::Ctx;
use crate::sb::{supabase_fetch, Opts, PcConfig};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

pub async fn fetch_usernames(ctx: &Ctx, ids: &[Option<String>]) -> HashMap<String, String> {
    let mut uniq: Vec<String> = vec![];
    for i in ids.iter().flatten() { if !i.is_empty() && !uniq.contains(i) { uniq.push(i.clone()); } }
    let mut map = HashMap::new();
    if uniq.is_empty() { return map; }
    let r = supabase_fetch(ctx, "/rest/v1/rpc/usernames", Opts::post_anon(json!({ "ids": uniq }))).await;
    for p in r.rows::<serde_json::Value>() {
        if let Some(id) = p.get("id").and_then(|v| v.as_str()) { map.insert(id.to_string(), p.get("username").and_then(|v| v.as_str()).unwrap_or("Membre").to_string()); }
    }
    map
}

pub async fn get_rarity(ctx: &Ctx) -> HashMap<String, f64> {
    let r = supabase_fetch(ctx, "/rest/v1/rpc/badge_rarity", Opts::post_anon(json!({}))).await;
    let mut map = HashMap::new();
    for x in r.rows::<serde_json::Value>() {
        let (h, t) = (x.get("holders").and_then(|v| v.as_f64()).unwrap_or(0.0), x.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0));
        if let Some(b) = x.get("badge_id").and_then(|v| v.as_str()) { map.insert(b.to_string(), if t > 0.0 { h / t * 100.0 } else { 0.0 }); }
    }
    map
}

pub async fn get_badges_of(ctx: &Ctx, uid: &str) -> Vec<String> {
    let r = supabase_fetch(ctx, "/rest/v1/rpc/user_badges_of", Opts::post_anon(json!({ "uid": uid }))).await;
    r.rows::<serde_json::Value>().iter().filter_map(|x| x.get("badge_id").and_then(|v| v.as_str()).map(String::from)).collect()
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PublicProfile {
    #[serde(default)] pub id: String,
    #[serde(default)] pub username: Option<String>,
    #[serde(default)] pub role: String,
    #[serde(default)] pub badge_title: Option<String>,
    #[serde(default)] pub bio: Option<String>,
    #[serde(default)] pub created_at: String,
    #[serde(default)] pub windows_version: Option<String>,
    #[serde(default)] pub pc_config: Option<PcConfig>,
    #[serde(default)] pub show_config: bool,
    #[serde(default)] pub friends_visibility: String,
    #[serde(default)] pub is_banned: bool,
}

pub async fn get_public_profile(ctx: &Ctx, username: &str) -> Option<PublicProfile> {
    supabase_fetch(ctx, "/rest/v1/rpc/public_profile", Opts::post_anon(json!({ "name": username }))).await.first::<PublicProfile>()
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct UserStats {
    #[serde(default)] pub bugs_reported: i64, #[serde(default)] pub bugs_resolved: i64,
    #[serde(default)] pub ideas_proposed: i64, #[serde(default)] pub ideas_accepted: i64, #[serde(default)] pub ideas_completed: i64,
    #[serde(default)] pub votes_cast: i64, #[serde(default)] pub hearts_given: i64,
    #[serde(default)] pub help_posts: i64, #[serde(default)] pub help_comments: i64, #[serde(default)] pub help_solutions: i64,
    #[serde(default)] pub news_posted: i64,
}

pub async fn get_user_stats(ctx: &Ctx, uid: &str) -> Option<UserStats> {
    let r = supabase_fetch(ctx, "/rest/v1/rpc/user_stats", Opts::post_anon(json!({ "uid": uid }))).await;
    if r.ok { r.data.and_then(|d| serde_json::from_value(d).ok()) } else { None }
}
