//! Port de src/lib/announcements.ts
use crate::ctx::Ctx;
use crate::format::{ms, now_ms};
use crate::sb::{rest, Announcement, Opts};

pub async fn get_active_announcements(ctx: &Ctx) -> Vec<Announcement> {
    let r = rest(ctx, "/announcements?select=*&order=created_at.desc&limit=50", Opts::anon()).await;
    let now = now_ms();
    let rank = |l: &str| match l { "high" => 0, "medium" => 1, _ => 2 };
    let mut v: Vec<Announcement> = r.rows::<Announcement>().into_iter().filter(|a| ms(&a.starts_at) <= now && ms(&a.ends_at) > now).collect();
    v.sort_by_key(|a| rank(&a.level));
    v
}
