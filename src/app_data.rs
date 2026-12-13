//! Port de src/lib/app-data.ts : fusion des versions statiques et des versions stables publiées dans Supabase
use crate::ctx::Ctx;
use crate::data::{self, FileRef, Logiciel, Section, Version, DB_APP_SLUG, REPO};
use crate::format::{fmt_release_iso, ms};
use crate::sb::{rest, Opts, StableChangelog};
use crate::screens::get_screenshots;
use std::cmp::Ordering;

#[derive(Clone)]
pub struct LiveApp {
    pub base: &'static Logiciel,
    pub versions: Vec<Version>,
    pub version: String,
    pub date_version: String,
    pub screenshots_version: String,
    pub github_url: String,
}
impl std::ops::Deref for LiveApp { type Target = Logiciel; fn deref(&self) -> &Logiciel { self.base } }

fn norm(v: &str) -> String {
    // NFD + suppression des diacritiques + minuscules : suffisant pour les titres de section en français
    v.chars().map(|c| match c {
        'à'|'â'|'ä'|'À'|'Â'|'Ä' => 'a', 'é'|'è'|'ê'|'ë'|'É'|'È'|'Ê'|'Ë' => 'e', 'î'|'ï'|'Î'|'Ï' => 'i',
        'ô'|'ö'|'Ô'|'Ö' => 'o', 'ù'|'û'|'ü'|'Ù'|'Û'|'Ü' => 'u', 'ç'|'Ç' => 'c', c => c,
    }).collect::<String>().to_lowercase()
}

fn parse_sections(content: Option<&str>, title: &str) -> Vec<Section> {
    let (mut new_, mut changed, mut fixed): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    let mut current = "new";
    for raw in content.unwrap_or("").lines() {
        let line = raw.trim();
        if line.is_empty() { continue; }
        if let Some(h) = line.strip_prefix("## ") {
            let h = norm(h);
            current = if h.starts_with("nouveaut") || h.starts_with("new") || h.starts_with("ajout") { "new" }
                else if h.starts_with("correct") || h.starts_with("fix") || h.starts_with("bug") { "fixed" } else { "changed" };
            continue;
        }
        let item = match line.chars().next() {
            Some('-') | Some('*') | Some('•') => { let r = &line[line.chars().next().unwrap().len_utf8()..]; if r.starts_with(char::is_whitespace) { r.trim_start().to_string() } else { line.to_string() } }
            _ => line.to_string(),
        };
        match current { "new" => new_.push(item), "fixed" => fixed.push(item), _ => changed.push(item) }
    }
    let secs: Vec<Section> = [("new", "Nouveautés", new_), ("changed", "Modifications", changed), ("fixed", "Corrections", fixed)]
        .into_iter().map(|(k, l, items)| Section { kind: k.into(), label: l.into(), items }).filter(|s| !s.items.is_empty()).collect();
    if secs.is_empty() { vec![Section { kind: "new".into(), label: "Nouveautés".into(), items: vec![title.to_string()] }] } else { secs }
}

fn last_segment(url: &str, fallback: String) -> String {
    match url.rsplit('/').next() { Some(s) if !s.is_empty() => s.to_string(), _ => fallback }
}

fn from_db(c: &StableChangelog) -> Version {
    let url = c.download_url.clone().unwrap_or_default();
    Version {
        version: c.version.clone(), nom: "Skript Draft".into(), date: fmt_release_iso(&c.published_at), titre: c.title.clone(),
        sections: parse_sections(c.content.as_deref(), &c.title), release_url: None,
        setup: FileRef { nom: last_segment(&url, format!("SkriptDraft-{}.exe", c.version)), url },
        portable: c.portable_url.as_ref().filter(|u| !u.is_empty()).map(|u| FileRef { url: u.clone(), nom: last_segment(u, format!("SkriptDraft-Portable-{}.exe", c.version)) }),
    }
}

pub fn cmp_version(a: &str, b: &str) -> Ordering {
    let p = |s: &str| s.split('.').map(|n| { let d: String = n.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect(); d.parse::<i64>().unwrap_or(0) }).collect::<Vec<_>>();
    let (pa, pb) = (p(a), p(b));
    for i in 0..pa.len().max(pb.len()) {
        let d = pa.get(i).copied().unwrap_or(0) - pb.get(i).copied().unwrap_or(0);
        if d != 0 { return d.cmp(&0); }
    }
    Ordering::Equal
}

async fn fetch_stable(ctx: &Ctx) -> Vec<StableChangelog> {
    if let Some(s) = ctx.with(|i| i.stable.clone()) { return s; }
    let r = rest(ctx, "/changelogs?channel=eq.stable&is_published=eq.true&order=published_at.desc&limit=200", Opts::anon()).await;
    let rows = if r.ok { r.rows::<StableChangelog>() } else { vec![] };
    ctx.with(|i| i.stable = Some(rows.clone()));
    rows
}

pub async fn get_app_live(ctx: &Ctx, slug: &str) -> Option<LiveApp> {
    let base = data::get_logiciel_by_slug(slug)?;
    let mut items: Vec<(i64, Version)> = base.versions.iter().map(|v| {
        let iso = data::changelog().iter().find(|e| e.version == v.version).map(|e| e.date.as_str()).unwrap_or("");
        (ms(iso), v.clone())
    }).collect();
    if slug == DB_APP_SLUG {
        for c in fetch_stable(ctx).await {
            if let Some(i) = items.iter().position(|x| x.1.version == c.version) { items.remove(i); }
            items.push((ms(&c.published_at), from_db(&c)));
        }
    }
    // tri stable (Array.prototype.sort) : date décroissante, puis numéro de version décroissant
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| cmp_version(&b.1.version, &a.1.version)));
    let versions: Vec<Version> = items.into_iter().map(|x| x.1).collect();
    let shots_version = versions.iter().find(|v| !get_screenshots(Some(&v.version)).is_empty()).map(|v| v.version.clone()).unwrap_or_else(|| versions[0].version.clone());
    Some(LiveApp {
        base, version: versions[0].version.clone(), date_version: versions[0].date.clone(), screenshots_version: shots_version,
        github_url: if base.github_url.is_empty() { REPO.into() } else { base.github_url.clone() }, versions,
    })
}

pub async fn get_all_apps_live(ctx: &Ctx) -> Vec<LiveApp> {
    let mut out = vec![];
    for a in data::get_all_logiciels() { if let Some(l) = get_app_live(ctx, &a.slug).await { out.push(l); } }
    out
}

pub async fn get_public_versions(ctx: &Ctx) -> Vec<String> {
    get_app_live(ctx, DB_APP_SLUG).await.map(|a| a.versions.iter().map(|v| v.version.clone()).collect()).unwrap_or_default()
}

pub async fn get_beta_versions(ctx: &Ctx) -> Vec<String> {
    let r = rest(ctx, "/changelogs?select=version&channel=eq.beta&is_published=eq.true&order=published_at.desc&limit=100", Opts::default()).await;
    if !r.ok { return vec![]; }
    let mut out: Vec<String> = vec![];
    if let Some(serde_json::Value::Array(a)) = &r.data {
        for x in a { if let Some(v) = x.get("version").and_then(|v| v.as_str()) { if !out.iter().any(|o| o == v) { out.push(v.to_string()); } } }
    }
    out
}

fn numeric_prefix(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut prev_dot = true; // un point doit être suivi d'un chiffre
    for c in s.chars() {
        if c.is_ascii_digit() { out.push(c); prev_dot = false; }
        else if c == '.' && !prev_dot && !out.is_empty() { out.push(c); prev_dot = true; }
        else { break; }
    }
    while out.ends_with('.') { out.pop(); }
    if out.is_empty() { None } else { Some(out) }
}

/// Version stable qui remplace une bêta (même numéro ou supérieur), ou None
pub fn beta_superseded_by(beta_version: &str, stable_versions: &[String]) -> Option<String> {
    let t = beta_version.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let base = numeric_prefix(t)?;
    let matches: Vec<&String> = stable_versions.iter().filter(|v| numeric_prefix(v.trim()).map(|sb| cmp_version(&sb, &base) != Ordering::Less).unwrap_or(false)).collect();
    if matches.is_empty() { return None; }
    let strip = |v: &str| -> String { match v.find(|c: char| !(c.is_ascii_digit() || c == '.')) { Some(i) => v[..i].to_string(), None => v.to_string() } };
    Some((*matches.iter().find(|v| cmp_version(&strip(v), &base) == Ordering::Equal).unwrap_or_else(|| matches.last().unwrap())).clone())
}
