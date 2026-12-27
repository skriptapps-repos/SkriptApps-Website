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
    let mut v: Vec<Announcement> = r.rows::<Announcement>().into_iter()
        .filter(|a| ms(&a.starts_at) <= now && ms(&a.ends_at) > now && visible(&a.audience) && matches!(a.scope.as_str(), "" | "all" | "site")).collect();
    v.sort_by_key(|a| rank(&a.level));
    v
}


// ---------------------------------------------------------------- Avertissements (site 4.3)
use maud::{html, Markup};

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct Warning {
    #[serde(default)] pub id: String,
    #[serde(default)] pub scope: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub level: String,
    #[serde(default)] pub starts_at: String,
    #[serde(default)] pub ends_at: String,
}

/// Avertissements en cours pour une portée : `"site"` (page d'accueil) ou le slug d'une application. `scope` ne vient que de valeurs validées.
pub async fn get_active_warnings(ctx: &Ctx, scope: &str) -> Vec<Warning> {
    if scope != "site" && crate::data::get_logiciel_by_slug(scope).is_none() { return vec![]; }
    let r = rest(ctx, &format!("/site_warnings?select=*&scope=eq.{scope}&order=created_at.desc&limit=50"), Opts::anon()).await;
    if !r.ok { return vec![]; }
    let now = now_ms();
    let rank = |l: &str| match l { "high" => 0, "special" => 1, _ => 2 };
    let mut v: Vec<Warning> = r.rows::<Warning>().into_iter().filter(|w| ms(&w.starts_at) <= now && ms(&w.ends_at) > now).collect();
    v.sort_by_key(|w| rank(&w.level));
    v
}

/// Encadrés colorés : jaune (modéré), rouge (grave), violet (spécial)
pub fn warnings_block(list: &[Warning]) -> Markup {
    html! {
        @if !list.is_empty() {
            div class="warn-stack" {
                @for w in list {
                    @let (cls, icon) = match w.level.as_str() { "high" => ("warn-high", "\u{1F6A8}"), "special" => ("warn-special", "\u{1F4E3}"), _ => ("warn-medium", "\u{26A0}\u{FE0F}") };
                    aside class=(format!("warn-box {cls}")) role=(if w.level == "high" { "alert" } else { "note" }) {
                        span class="warn-ico" aria-hidden="true" { (icon) }
                        div {
                            strong { (w.title) }
                            @if !w.description.is_empty() { p { (w.description) } }
                            small { "Affiché jusqu’au " (crate::format::fmt_date_time(Some(&w.ends_at))) }
                        }
                    }
                }
            }
        }
    }
}

