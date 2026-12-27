//! Port de src/lib/app-data.ts : fusion des versions statiques et des versions stables publiées dans Supabase
use crate::ctx::Ctx;
use crate::data::{self, CfgKind, FileRef, Logiciel, Section, Version, DB_APP_SLUG, REPO};
use crate::format::{fmt_release_iso, ms, now_ms};
use crate::sb::{rest, supabase_fetch, Opts, StableChangelog};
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
    /// au moins une version bêta est publiée
    pub has_beta: bool,
    /// systèmes compatibles : déduits des liens de la dernière version publiée (sinon valeurs de apps.json)
    pub os_list: Vec<String>,
    /// date de publication (ms) de la dernière version stable, 0 si aucune
    pub released_ms: i64,
    /// date (ms) de la plus ancienne version stable, 0 si aucune
    pub first_released_ms: i64,
}

/// durée d’affichage des badges « Nouveau » et « Mise à jour »
const FRESH_MS: i64 = 3 * 86_400_000;
impl LiveApp {
    /// L'application est « sortie » dès qu'au moins une version stable est publiée (badge vert « Disponible »)
    pub fn released(&self) -> bool { !self.versions.is_empty() }
    /// Pas encore de version stable, mais une bêta est publiée (badge violet « Bêta »)
    pub fn is_beta(&self) -> bool { !self.released() && self.has_beta }
    /// première version stable sortie depuis 3 jours au plus
    pub fn is_new(&self) -> bool { self.released() && self.first_released_ms > 0 && (now_ms() - self.first_released_ms) <= FRESH_MS }
    /// nouvelle version stable (hors première) sortie depuis 3 jours au plus
    pub fn is_updated(&self) -> bool { self.released() && !self.is_new() && self.released_ms > 0 && (now_ms() - self.released_ms) <= FRESH_MS }
    /// texte du badge violet temporaire
    pub fn fresh_label(&self) -> Option<&'static str> {
        if self.is_new() { Some("Nouveau") } else if self.is_updated() { Some("Mise à jour") } else { None }
    }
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

fn fr(u: &Option<String>, prefix: &str, label: &str, version: &str) -> Option<FileRef> {
    u.as_ref().filter(|x| !x.is_empty()).map(|x| FileRef { url: x.clone(), nom: last_segment(x, format!("{prefix}-{label}-{version}")) })
}

fn from_db(c: &StableChangelog, app_nom: &str) -> Version {
    let url = c.download_url.clone().unwrap_or_default();
    let prefix = app_nom.replace(' ', "");
    Version {
        version: c.version.clone(), nom: app_nom.to_string(), date: fmt_release_iso(&c.published_at), titre: c.title.clone(),
        sections: parse_sections(c.content.as_deref(), &c.title), release_url: None,
        setup: FileRef { nom: last_segment(&url, format!("{prefix}-{}.exe", c.version)), url },
        portable: c.portable_url.as_ref().filter(|u| !u.is_empty()).map(|u| FileRef { url: u.clone(), nom: last_segment(u, format!("{prefix}-Portable-{}.exe", c.version)) }),
        mac_setup: fr(&c.mac_url, &prefix, "macOS", &c.version),
        mac_portable: fr(&c.mac_portable_url, &prefix, "macOS-Portable", &c.version),
        linux_setup: fr(&c.linux_url, &prefix, "Linux", &c.version),
        linux_portable: fr(&c.linux_portable_url, &prefix, "Linux-Portable", &c.version),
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

#[derive(serde::Deserialize)]
struct BetaApp { #[serde(default)] app: String }

/// Applications ayant une version bêta publiée (fonction SQL `beta_apps`, migration 14 : lisible sans compte)
async fn fetch_beta_apps(ctx: &Ctx) -> Vec<String> {
    if let Some(s) = ctx.with(|i| i.beta_apps.clone()) { return s; }
    let r = supabase_fetch(ctx, "/rest/v1/rpc/beta_apps", Opts::post_anon(serde_json::json!({}))).await;
    let rows: Vec<String> = if r.ok {
        r.rows::<BetaApp>().into_iter().map(|b| if b.app.is_empty() { DB_APP_SLUG.to_string() } else { b.app }).collect()
    } else { vec![] };
    ctx.with(|i| i.beta_apps = Some(rows.clone()));
    rows
}

pub async fn get_app_live(ctx: &Ctx, slug: &str) -> Option<LiveApp> {
    let base = data::get_logiciel_by_slug(slug)?;
    let mut items: Vec<(i64, Version)> = base.versions.iter().map(|v| {
        let iso = data::changelog().iter().find(|e| e.version == v.version).map(|e| e.date.as_str()).unwrap_or("");
        (ms(iso), v.clone())
    }).collect();
    for c in fetch_stable(ctx).await {
        // les anciens changelogs (sans colonne `app`) appartiennent à Skript Draft
        let owner = if c.app.is_empty() { DB_APP_SLUG } else { c.app.as_str() };
        if owner != base.slug { continue; }
        if let Some(i) = items.iter().position(|x| x.1.version == c.version) { items.remove(i); }
        items.push((ms(&c.published_at), from_db(&c, &base.nom)));
    }
    // tri stable (Array.prototype.sort) : date décroissante, puis numéro de version décroissant
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| cmp_version(&b.1.version, &a.1.version)));
    let released_ms = items.first().map(|x| x.0).unwrap_or(0);
    let first_released_ms = items.last().map(|x| x.0).unwrap_or(0);
    let os_list: Vec<String> = items.first().map(|x| x.1.oses()).filter(|o| !o.is_empty()).unwrap_or_else(|| base.plateformes.clone());
    let has_beta = fetch_beta_apps(ctx).await.iter().any(|a| a == &base.slug);
    let versions: Vec<Version> = items.into_iter().map(|x| x.1).collect();
    let first = versions.first().cloned();
    // les captures d'écran du site ne concernent que Skript Draft
    let shots_version = if slug == DB_APP_SLUG {
        versions.iter().find(|v| !get_screenshots(Some(&v.version)).is_empty()).map(|v| v.version.clone()).or_else(|| first.as_ref().map(|v| v.version.clone())).unwrap_or_default()
    } else { String::new() };
    Some(LiveApp {
        base, version: first.as_ref().map(|v| v.version.clone()).unwrap_or_default(), date_version: first.as_ref().map(|v| v.date.clone()).unwrap_or_default(),
        screenshots_version: shots_version,
        github_url: if !base.github_url.is_empty() { base.github_url.clone() } else if slug == DB_APP_SLUG { REPO.into() } else { String::new() }, versions,
        has_beta, released_ms, first_released_ms, os_list,
    })
}

pub async fn get_all_apps_live(ctx: &Ctx) -> Vec<LiveApp> {
    let mut out = vec![];
    for a in data::get_all_logiciels() { if let Some(l) = get_app_live(ctx, &a.slug).await { out.push(l); } }
    out
}

pub async fn get_public_versions(ctx: &Ctx, slug: &str) -> Vec<String> {
    get_app_live(ctx, slug).await.map(|a| a.versions.iter().map(|v| v.version.clone()).collect()).unwrap_or_default()
}

pub async fn get_beta_versions(ctx: &Ctx, slug: &str) -> Vec<String> {
    // `slug` ne vient que de data::get_logiciel_by_slug : jamais d'une saisie libre
    if data::get_logiciel_by_slug(slug).is_none() { return vec![]; }
    let q = format!("/changelogs?select=version&channel=eq.beta&is_published=eq.true&app=eq.{slug}&order=published_at.desc&limit=100");
    let r = rest(ctx, &q, Opts::default()).await;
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

// ---------------------------------------------------------------- configuration recommandée
/// (application, élément, valeur) : valeurs modifiées depuis le panel admin (table `app_configs`, migration 15)
pub type CfgRow = (String, String, String);
#[derive(serde::Deserialize)]
struct CfgRowDb { #[serde(default)] app: String, #[serde(default)] field: String, #[serde(default)] value: String }

pub async fn fetch_config_overrides(ctx: &Ctx) -> Vec<CfgRow> {
    let r = rest(ctx, "/app_configs?select=app,field,value&limit=1000", Opts::anon()).await;
    if r.ok { r.rows::<CfgRowDb>().into_iter().map(|x| (x.app, x.field, x.value)).collect() } else { vec![] }
}

/// (clé, libellé, valeur) pour les 6 éléments d'une configuration : la valeur modifiée en admin si elle existe, sinon celle de apps.json
pub fn effective_config(base: &Logiciel, rows: &[CfgRow], kind: CfgKind) -> Vec<(&'static str, &'static str, String)> {
    let defaults = match kind { CfgKind::Min => &base.config_min, CfgKind::Rec => &base.config };
    crate::data::CFG_FIELDS.iter().map(|(k, l)| {
        let field = kind.field(k);
        let over = rows.iter().find(|r| r.0 == base.slug && r.1 == field).map(|r| r.2.trim().to_string()).filter(|v| !v.is_empty());
        let v = over.unwrap_or_else(|| defaults.get(*k).cloned().unwrap_or_default());
        (*k, *l, v)
    }).collect()
}

/// Pour chaque configuration qui a au moins un élément renseigné : (type, lignes (libellé, valeur))
pub type AppConfig = Vec<(CfgKind, Vec<(&'static str, String)>)>;

pub async fn get_app_config(ctx: &Ctx, base: &Logiciel) -> AppConfig {
    let rows = fetch_config_overrides(ctx).await;
    CfgKind::ALL.into_iter().map(|kind| {
        (kind, effective_config(base, &rows, kind).into_iter().filter(|x| !x.2.is_empty()).map(|x| (x.1, x.2)).collect::<Vec<_>>())
    }).filter(|x| !x.1.is_empty()).collect()
}
