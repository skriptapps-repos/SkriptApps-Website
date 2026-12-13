//! Port de src/lib/announcements.ts
use crate::ctx::Ctx;
use crate::format::{ms, now_ms};
use crate::sb::{rest, Announcement, Opts};

/// `role` : rôle du visiteur connecté (None = visiteur anonyme). Une bannière ciblée n'est montrée qu'à son public ("all" ou vide = tout le monde).
pub async fn get_active_announcements(ctx: &Ctx, role: Option<&str>) -> Vec<Announcement> {
    let r = rest(ctx, "/announcements?select=*&order=created_at.desc&limit=50", Opts::anon()).await;
    let now = now_ms();
    let rank = |l: &str| match l { "high" => 0, "special" => 1, "medium" => 2, _ => 3 };
    let visible = |aud: &str| aud.is_empty() || aud == "all" || role == Some(aud);
    let mut v: Vec<Announcement> = r.rows::<Announcement>().into_iter().filter(|a| ms(&a.starts_at) <= now && ms(&a.ends_at) > now && visible(&a.audience)).collect();
    v.sort_by_key(|a| rank(&a.level));
    v
}
