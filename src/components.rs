//! Composants serveur partagés (Pill, UserLink, BadgePill, TextBlock, StatsGrid, Select, PcConfigFields, formulaires…)
use crate::badges::{badge_by_id, badge_tier, fmt_pct};
use crate::config::{SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::format::{enc, BAN_REASONS, BAN_UNITS, REPORT_REASONS};
use crate::pc::{CPU_BRANDS, GPU_BRANDS, PC_TYPES, STORAGE_TECHS, STORAGE_TYPES};
use crate::sb::PcConfig;
use crate::users::UserStats;
use maud::{html, Markup};
use std::sync::atomic::{AtomicUsize, Ordering};

pub type Opts = Vec<(String, String)>;
pub fn opts(p: &[(&str, &str)]) -> Opts { p.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect() }
pub fn opts_same(p: &[&str]) -> Opts { p.iter().map(|v| (v.to_string(), v.to_string())).collect() }

// ---------------------------------------------------------------- Pill & tons
/// Pastilles de filtre par application : chaque pastille est un lien `base?app=slug` (la pastille « toutes » retire le paramètre).
/// `list` = (slug, libellé). `current` = slug actif ou chaîne vide.
pub fn app_chips(base: &str, current: &str, all_label: &str, list: &[(String, String)]) -> Markup {
    let sep = if base.contains('?') { '&' } else { '?' };
    html! {
        nav class="app-chips" aria-label="Filtrer par application" {
            a class=(if current.is_empty() { "app-chip on" } else { "app-chip" }) href=(base) { (all_label) }
            @for (slug, label) in list {
                a class=(if current == slug.as_str() { "app-chip on" } else { "app-chip" }) href=(format!("{base}{sep}app={slug}")) { (label) }
            }
        }
    }
}

/// Choix « pour quoi ? » des actualités et du forum d'aide : général, site internet ou une application
pub fn scope_opts() -> Opts {
    let mut o: Opts = vec![("general".to_string(), "Général (toute la suite)".to_string()), ("site".to_string(), "Site internet".to_string())];
    o.extend(crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.nom.clone())));
    o
}
pub fn scope_chips() -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = vec![("general".to_string(), "Général".to_string()), ("site".to_string(), "Site internet".to_string())];
    o.extend(crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.court.clone())));
    o
}
pub fn scope_label(slug: &str) -> String {
    match slug {
        "" | "general" => "Général".to_string(),
        "site" => "Site internet".to_string(),
        s => crate::data::get_logiciel_by_slug(s).map(|a| a.nom.clone()).unwrap_or_else(|| s.to_string()),
    }
}

/// liens de téléchargement d'une ligne `changelogs` : (système, setup, portable)
pub fn row_os_links(c: &serde_json::Value) -> Vec<(&'static str, Option<String>, Option<String>)> {
    let g = |k: &str| c.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from);
    [("Windows", "download_url", "portable_url"), ("macOS", "mac_url", "mac_portable_url"), ("Linux", "linux_url", "linux_portable_url")]
        .iter().map(|(os, a, b)| (*os, g(*a), g(*b))).filter(|x| x.1.is_some() || x.2.is_some()).collect()
}

pub fn pill(tone: &str, children: Markup) -> Markup { html! { span class=(format!("ac-pill {tone}")) { (children) } } }
pub fn bug_tone(s: &str) -> &'static str { match s { "open" => "err", "in_progress" => "warn", "resolved" => "ok", _ => "neutral" } }
pub fn severity_tone(s: &str) -> &'static str { match s { "low" => "neutral", "normal" => "info", "critical" => "err", _ => "neutral" } }
pub fn feature_tone(s: &str) -> &'static str { match s { "planned" => "info", "in_progress" => "warn", "completed" => "ok", "declined" => "err", _ => "neutral" } }
pub fn role_tone(s: &str) -> &'static str { match s { "beta" => "violet", "moderator" => "info", "admin" => "err", _ => "neutral" } }

pub fn user_link(username: Option<&str>, class: &str) -> Markup {
    match username.filter(|u| !u.is_empty()) {
        None => html! { span class="muted" { "Anonyme" } },
        Some(u) => html! { a href=(format!("/u/{}", enc(u))) class=(format!("ac-user {class}").trim()) { (u) } },
    }
}

pub fn badge_pill(id: Option<&str>, pct: Option<f64>, show_pct: bool) -> Markup {
    let Some(b) = badge_by_id(id) else { return html! {} };
    html! {
        span class=(format!("bd bd-{}", badge_tier(b.id, pct))) title=(b.condition) {
            span aria-hidden="true" { (b.emoji) } " " (b.label)
            @if show_pct { @if let Some(p) = pct { small { (fmt_pct(p)) } } }
        }
    }
}

/// Texte brut : « ## Titre » → sous-titre, « - élément » → puce, le reste → paragraphe
pub fn text_block(text: Option<&str>) -> Markup {
    let Some(text) = text.filter(|t| !t.is_empty()) else { return html! {} };
    enum N { Ul(Vec<String>), H(String), P(String) }
    let mut nodes: Vec<N> = vec![];
    let mut bullets: Vec<String> = vec![];
    for raw in text.split('\n') {
        let line = raw.trim();
        let mut ch = line.chars();
        let first = ch.next();
        let rest = ch.as_str();
        if matches!(first, Some('-') | Some('*') | Some('•')) && rest.starts_with(char::is_whitespace) {
            bullets.push(rest.trim_start().to_string());
            continue;
        }
        if !bullets.is_empty() { nodes.push(N::Ul(std::mem::take(&mut bullets))); }
        if line.is_empty() { continue; }
        if let Some(h) = line.strip_prefix("## ") { nodes.push(N::H(h.to_string())); } else { nodes.push(N::P(line.to_string())); }
    }
    if !bullets.is_empty() { nodes.push(N::Ul(bullets)); }
    html! {
        div class="ac-text" {
            @for n in &nodes { @match n {
                N::Ul(b) => { ul class="ticks" { @for i in b { li { (i) } } } }
                N::H(h) => { h4 class="ac-sub" { (h) } }
                N::P(p) => { p { (p) } }
            } }
        }
    }
}

pub fn stats_grid(stats: Option<&UserStats>, hide_empty: bool) -> Markup {
    let Some(s) = stats else { return html! { p class="muted" { "Statistiques indisponibles." } } };
    let all: [(i64, &str, &str); 11] = [
        (s.bugs_resolved, "Bugs corrigés", "✅"), (s.bugs_reported, "Bugs signalés", "🐞"), (s.ideas_proposed, "Idées proposées", "💡"),
        (s.ideas_accepted, "Idées acceptées", "👍"), (s.ideas_completed, "Idées réalisées", "🚀"), (s.votes_cast, "Votes sur des idées", "🗳️"),
        (s.hearts_given, "Cœurs sur des actus", "💜"), (s.help_posts, "Questions posées", "❓"), (s.help_comments, "Réponses au forum", "💬"),
        (s.help_solutions, "Solutions validées", "🎓"), (s.news_posted, "Actus publiées", "📰"),
    ];
    let items: Vec<_> = all.iter().filter(|i| !hide_empty || i.0 > 0).collect();
    if items.is_empty() { return html! { p class="muted" { "Pas encore de statistiques." } }; }
    html! { div class="ac-stats-grid" { @for i in items { div class="ac-stat" { b { (i.0) } span { span aria-hidden="true" { (i.2) } " " (i.1) } } } } }
}

// ---------------------------------------------------------------- Select (rendu client : public/js/forms.js)
static SEL_ID: AtomicUsize = AtomicUsize::new(0);
pub fn select(name: &str, options: &Opts, default: &str, placeholder: &str, disabled: bool, class: &str) -> Markup {
    let id = format!("sel-{}", SEL_ID.fetch_add(1, Ordering::Relaxed));
    let cur = options.iter().find(|(v, _)| v == default);
    let json = serde_json::Value::Array(options.iter().map(|(v, l)| serde_json::json!({ "value": v, "label": l })).collect()).to_string();
    let cls = format!("ac-select{} {}", if disabled { " disabled" } else { "" }, class);
    html! {
        div class=(cls.trim()) data-select data-options=(json) data-placeholder=(placeholder) data-list-id=(id) {
            input type="hidden" name=(name) value=(default);
            button type="button" class="ac-select-btn" disabled[disabled] aria-haspopup="listbox" aria-expanded="false" aria-controls=(id) {
                span class=(if cur.is_some() { "" } else { "ph" }) { (cur.map(|c| c.1.as_str()).unwrap_or(placeholder)) }
                svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" { path d="M6 9l6 6 6-6" {} }
            }
        }
    }
}

fn field(label: &str, inner: Markup) -> Markup { html! { div class="ac-field" { span { (label) } (inner) } } }

pub fn pc_fields(v: Option<&PcConfig>) -> Markup {
    let d = PcConfig::default();
    let v = v.unwrap_or(&d);
    let g = |o: &Option<String>| o.clone().unwrap_or_default();
    let inp = |name: &str, val: String, ph: &str| html! { input class="ac-input" name=(name) value=(val) maxlength="60" placeholder=(ph); };
    html! {
        fieldset class="ac-pc" {
            legend { "Configuration PC" }
            div class="ac-row-split" {
                (field("Type", select("pc_type", &opts(&PC_TYPES), &g(&v.r#type), "Fixe ou portable", false, "")))
                (field("Processeur : marque", select("pc_cpu_brand", &opts_same(&CPU_BRANDS), &g(&v.cpu_brand), "Marque", false, "")))
                (field("Processeur : modèle", inp("pc_cpu_model", g(&v.cpu_model), "Core i7-13700K")))
                (field("RAM : quantité", inp("pc_ram_size", g(&v.ram_size), "16 Go")))
                (field("RAM : vitesse", inp("pc_ram_speed", g(&v.ram_speed), "3200 MHz")))
                (field("Carte graphique : marque", select("pc_gpu_brand", &opts_same(&GPU_BRANDS), &g(&v.gpu_brand), "Marque", false, "")))
                (field("Carte graphique : modèle", inp("pc_gpu_model", g(&v.gpu_model), "RTX 4070")))
                (field("Stockage : type", select("pc_storage_type", &opts_same(&STORAGE_TYPES), &g(&v.storage_type), "SSD / HDD", false, "")))
                (field("Stockage : quantité", inp("pc_storage_size", g(&v.storage_size), "1 To")))
                (field("Stockage : technologie", select("pc_storage_tech", &opts_same(&STORAGE_TECHS), &g(&v.storage_tech), "NVMe, SATA…", false, "")))
            }
        }
    }
}

// ---------------------------------------------------------------- Uploads directs vers Supabase Storage
fn storage_attrs() -> (String, String) { (SUPABASE_URL.clone(), SUPABASE_ANON_KEY.clone()) }

pub fn screenshot_input() -> Markup {
    let (u, k) = storage_attrs();
    html! {
        div class="ac-field ac-shot-input" data-shot-input data-sb-url=(u) data-sb-key=(k) {
            span { "Capture d’écran (facultatif, 5 Mo max)" }
            input type="hidden" name="screenshot_path" value="";
            div class="ac-file" {
                input id="shot-file" class="ac-sr" type="file" accept="image/png,image/jpeg,image/webp,image/gif";
                label for="shot-file" class="btn ac-file-btn" { span aria-hidden="true" { "📎" } " Choisir une image" }
                span class="ac-file-name" { "Aucun fichier choisi" }
            }
        }
    }
}

pub fn evidence_input() -> Markup {
    let (u, k) = storage_attrs();
    html! {
        div class="ac-field ac-shot-input" data-evidence-input data-sb-url=(u) data-sb-key=(k) {
            span { "Preuves : captures d’écran (facultatif, 5 max., 5 Mo chacune)" }
            input type="hidden" name="evidence_paths" value="";
            div class="ac-file" {
                input id="evid-file" class="ac-sr" type="file" multiple accept="image/png,image/jpeg,image/webp,image/gif";
                label for="evid-file" class="btn ac-file-btn" { span aria-hidden="true" { "📎" } " Ajouter des captures" }
                span class="ac-file-name" { "Aucun fichier choisi" }
            }
        }
    }
}

// ---------------------------------------------------------------- Formulaires
pub fn bug_form(app_slug: &str, app_nom: &str, channel: &str, versions: &[String], windows_version: &str, pc: Option<&PcConfig>, anonymous: bool) -> Markup {
    if versions.is_empty() {
        return html! { p class="muted" { "Aucune version " (if channel == "beta" { "bêta" } else { "publique" }) " de " (app_nom) " disponible pour l’instant : le signalement est impossible." } };
    }
    let vopts: Opts = versions.iter().map(|v| (v.clone(), format!("v{v}"))).collect();
    // le champ « système » s'adapte aux plateformes de l'application
    let windows_only = crate::data::get_logiciel_by_slug(app_slug).map(|a| a.plateformes.iter().all(|p| p.as_str() == "Windows")).unwrap_or(true);
    let (os_label, os_ph) = if windows_only { ("Version de Windows", "Windows 11 24H2") } else { ("Système d’exploitation", "Windows 11, macOS 15, Ubuntu 24.04…") };
    html! {
        form action="/actions/submit-bug-report" method="post" class="ac-form" {
            input type="hidden" name="channel" value=(channel);
            input type="hidden" name="app" value=(app_slug);
            input type="text" name="website" tabindex="-1" autocomplete="off" aria-hidden="true" class="ac-hp";
            div class="ac-row-split" {
                label class="ac-field" { span { "Application" } input class="ac-input" value=(app_nom) readonly; }
                label class="ac-field" { span { "Titre" } input class="ac-input" name="title" minlength="4" maxlength="140" required; }
                div class="ac-field" { span { "Sévérité" } (select("severity", &opts(&[("low", "Faible"), ("normal", "Normale"), ("critical", "Critique")]), "normal", "Choisir…", false, "")) }
                div class="ac-field" { span { "Version de " (app_nom) } (select("app_version", &vopts, "", "Choisir une version…", false, "")) }
                label class="ac-field" { span { (os_label) } input class="ac-input" name="windows_version" maxlength="120" value=(windows_version) placeholder=(os_ph); }
            }
            (pc_fields(pc))
            @if anonymous { label class="ac-field" { span { "Contact (facultatif : e-mail pour te répondre)" } input class="ac-input" name="contact" type="email" maxlength="200"; } }
            label class="ac-field" { span { "Description (étapes pour reproduire, résultat attendu, résultat obtenu)" } textarea class="ac-input" name="description" minlength="15" maxlength="4000" required {} }
            (screenshot_input())
            div { button type="submit" class="btn btn-primary" { "Envoyer le rapport" } }
        }
    }
}

pub fn ban_form(user_id: &str, moderator: bool, return_to: &str) -> Markup {
    html! {
        form action="/actions/ban-user" method="post" class="ac-form" style="margin-top:.6rem" {
            input type="hidden" name="user_id" value=(user_id);
            input type="hidden" name="return_to" value=(return_to);
            div class="ac-field" { span { "Motif" } (select("reason", &opts(&BAN_REASONS), "", "Choisir un motif…", false, "")) }
            label class="ac-field" { span { "Description (obligatoire pour « Autre »)" } textarea class="ac-input" name="description" maxlength="1500" style="min-height:80px" {} }
            (evidence_input())
            div class="ac-row-split" {
                label class="ac-field" { span { "Durée" } input class="ac-input" type="number" name="amount" min="1" max="1000" value="7"; }
                div class="ac-field" { span { "Unité" } (select("unit", &opts(&BAN_UNITS), "days", "Choisir…", false, "")) }
            }
            @if moderator { p class="muted small" { "En tant que modérateur, tu peux bannir pour 30 jours maximum (ni modérateur, ni administrateur)." } }
            @else { label class="ac-check" { input type="checkbox" name="permanent"; " Bannissement définitif (ignore la durée)" } }
            div { button type="submit" class="btn ac-btn-danger" { "Bannir ce compte" } }
        }
    }
}

pub fn report_form(target_type: &str, target_id: &str, return_to: &str, profile_choice: bool, label: &str) -> Markup {
    html! {
        details class="ac-edit ac-report" data-anim-details {
            summary { (label) }
            form action="/actions/submit-report" method="post" class="ac-form" style="margin-top:.5rem" {
                input type="hidden" name="target_id" value=(target_id);
                input type="hidden" name="return_to" value=(return_to);
                @if profile_choice {
                    div class="ac-field" { span { "Que signaler ?" } (select("target_type", &opts(&[("profile", "Profil"), ("username", "Pseudo"), ("bio", "Bio")]), "profile", "Choisir…", false, "")) }
                } @else { input type="hidden" name="target_type" value=(target_type); }
                div class="ac-field" { span { "Motif" } (select("reason", &opts(&REPORT_REASONS), "", "Choisir un motif…", false, "")) }
                label class="ac-field" { span { "Description (facultative, obligatoire pour « Autre »)" } textarea class="ac-input" name="details" maxlength="1000" style="min-height:70px" {} }
                div { button type="submit" class="btn ac-btn-danger" { "Envoyer le signalement" } }
            }
        }
    }
}

