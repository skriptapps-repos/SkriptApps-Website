//! Mise en page globale (src/app/layout.js) et composants serveur : Topbar, TabBar, MobileNav, Logo, DlLink, UnsignedNote…
use crate::act::{ban_message, is_banned};
use crate::announcements::get_active_announcements;
use crate::app_data::get_app_live;
use crate::config::SITE_VERSION;
use crate::ctx::Ctx;
use crate::data::get_all_logiciels;
use crate::format::fmt_date_time;
use crate::locks::get_locks;
use crate::sb::{get_current_profile, Profile};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::{html, Markup, PreEscaped, DOCTYPE};

pub const DEFAULT_TITLE: &str = "Skript Draft — Hub & releases";
pub const DEFAULT_DESC: &str = "Skript Draft : le cahier numérique pour prendre et organiser ses cours, sur Windows. Téléchargements, notes de version et anciennes versions.";

// Applique le thème enregistré (ou celui du système) avant l'affichage, pour éviter tout flash
const THEME_INIT: &str = "try{var m=localStorage.getItem('skript-mode');if(!m&&matchMedia('(prefers-color-scheme: dark)').matches)m='dark';if(m)document.documentElement.dataset.mode=m}catch(e){}";

// ---------------------------------------------------------------- petits composants
pub fn logo(class: &str, size: Option<&str>) -> Markup {
    let style = size.map(|s| format!(" style=\"width:{s};height:{s}\"")).unwrap_or_default();
    PreEscaped(format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" class="{class}"{style} aria-label="Logo Skript Draft"><defs><linearGradient id="skript-bg" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="#7c3aed"></stop><stop offset="55%" stop-color="#a855f7"></stop><stop offset="100%" stop-color="#ec4899"></stop></linearGradient><linearGradient id="glass-sheen" x1="0%" y1="0%" x2="0%" y2="100%"><stop offset="0%" stop-color="#ffffff" stop-opacity="0.28"></stop><stop offset="100%" stop-color="#ffffff" stop-opacity="0.0"></stop></linearGradient><filter id="soft-shadow" x="-15%" y="-15%" width="130%" height="130%"><feDropShadow dx="0" dy="12" stdDeviation="14" flood-color="#2e1065" flood-opacity="0.28"></feDropShadow></filter></defs><rect x="24" y="24" width="464" height="464" rx="112" fill="url(#skript-bg)"></rect><rect x="24" y="24" width="464" height="464" rx="112" fill="url(#glass-sheen)"></rect><rect x="26" y="26" width="460" height="460" rx="110" fill="none" stroke="#ffffff" stroke-opacity="0.22" stroke-width="4"></rect><g filter="url(#soft-shadow)"><rect x="128" y="108" width="236" height="296" rx="34" fill="#ffffff"></rect><line x1="176" y1="126" x2="176" y2="386" stroke="#ec4899" stroke-opacity="0.45" stroke-width="5" stroke-linecap="round"></line><rect x="198" y="164" width="126" height="16" rx="8" fill="#7c3aed" fill-opacity="0.85"></rect><rect x="198" y="206" width="110" height="14" rx="7" fill="#94a3b8" fill-opacity="0.55"></rect><rect x="198" y="244" width="124" height="14" rx="7" fill="#94a3b8" fill-opacity="0.55"></rect><rect x="198" y="282" width="76" height="14" rx="7" fill="#94a3b8" fill-opacity="0.55"></rect></g><g transform="translate(332, 312) rotate(38)"><rect x="-18" y="-76" width="36" height="112" rx="12" fill="#1e1b4b" stroke="#ffffff" stroke-width="6"></rect><rect x="-15" y="12" width="30" height="10" fill="#ec4899"></rect><polygon points="-16,36 16,36 0,68" fill="#ffffff" stroke="#1e1b4b" stroke-width="5" stroke-linejoin="round"></polygon></g></svg>"##))
}

pub fn chev() -> Markup {
    PreEscaped(r#"<svg class="chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"></path></svg>"#.to_string())
}

fn shield() -> Markup {
    PreEscaped(r#"<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 3v5c0 5-3.4 8.4-8 10-4.6-1.6-8-5-8-10V6l8-3z"></path><path d="M12 8v4.5M12 15.5v.01"></path></svg>"#.to_string())
}

/// variant « full » : encadré complet · « short » : une ligne
pub fn unsigned_note(full: bool) -> Markup {
    if full {
        html! {
            aside class="note" role="note" {
                (shield())
                div {
                    strong { "Application non signée numériquement" }
                    p {
                        "Skript Draft n’est pas signée numériquement : au lancement, Windows peut afficher le message « Windows a protégé votre ordinateur ». C’est normal. Clique alors sur " b { "Informations complémentaires" } ", puis sur " b { "Exécuter quand même" } "."
                    }
                }
            }
        }
    } else {
        html! {
            p class="note-s" {
                (shield())
                span { "Application non signée : si Windows affiche « Windows a protégé votre ordinateur », clique sur " b { "Informations complémentaires" } " puis sur " b { "Exécuter quand même" } "." }
            }
        }
    }
}

/// Bouton / lien de téléchargement qui se grise quand l'administrateur a bloqué la fonction
pub fn dl_link(href: &str, locked: bool, class: &str, internal: bool, children: Markup) -> Markup {
    if locked {
        html! { span class=(format!("{class} is-locked")) aria-disabled="true" title="Temporairement indisponible" { (children) } }
    } else if internal {
        html! { a class=(class) href=(href) { (children) } }
    } else {
        html! { a class=(class) href=(href) rel="noopener noreferrer" { (children) } }
    }
}

pub fn style_i(i: usize) -> String { format!("--i:{i}") }

// ---------------------------------------------------------------- navigation
#[derive(Clone)]
pub struct NavItem { pub href: String, pub label: String, pub exact: bool, pub disabled: bool, pub notice: String }
impl NavItem {
    pub fn new(href: impl Into<String>, label: impl Into<String>) -> Self { NavItem { href: href.into(), label: label.into(), exact: false, disabled: false, notice: String::new() } }
    pub fn exact(mut self) -> Self { self.exact = true; self }
}
#[derive(Clone)]
pub struct NavAction { pub href: String, pub label: String, pub kind: &'static str, pub locked: bool }

fn is_active(i: &NavItem, path: &str) -> bool {
    !i.disabled && (if i.exact { path == i.href } else { path == i.href || path.starts_with(&format!("{}/", i.href)) })
}

pub fn tab_bar(items: &[NavItem], label: &str, path: &str) -> Markup {
    let active = items.iter().position(|i| is_active(i, path));
    html! {
        nav class="rb-tabs" aria-label=(label) data-tabbar {
            span class="rb-pill" style="width:0px;opacity:0;transform:translateX(-3px);transition:none" {}
            @for (n, i) in items.iter().enumerate() {
                @if i.disabled {
                    button type="button" class="rb-tab is-disabled" aria-disabled="true" data-notice=(if i.notice.is_empty() { "Indisponible pour le moment." } else { i.notice.as_str() }) { (i.label) span class="rb-dot" aria-hidden="true" {} }
                } @else if Some(n) == active {
                    a href=(i.href) class="rb-tab on" aria-current="page" { (i.label) }
                } @else {
                    a href=(i.href) class="rb-tab" { (i.label) }
                }
            }
        }
    }
}

fn json_items(items: &[NavItem]) -> String {
    serde_json::Value::Array(items.iter().map(|i| serde_json::json!({ "href": i.href, "label": i.label, "exact": i.exact, "disabled": i.disabled, "notice": i.notice })).collect()).to_string()
}
fn json_actions(a: &[NavAction]) -> String {
    serde_json::Value::Array(a.iter().map(|x| serde_json::json!({ "href": x.href, "label": x.label, "kind": x.kind, "locked": x.locked })).collect()).to_string()
}

pub fn mobile_nav(items: &[NavItem], actions: &[NavAction]) -> Markup {
    html! {
        div class="mnav" data-mnav data-items=(json_items(items)) data-actions=(json_actions(actions)) {
            button type="button" class="mnav-btn" aria-expanded="false" aria-controls="mnav-panel" {
                svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true" { path d="M4 7h16M4 12h16M4 17h16" {} }
                span { "Menu" }
            }
        }
    }
}

async fn topbar(ctx: &Ctx, path: &str) -> Markup {
    let apps = get_all_logiciels();
    let first = apps[0];
    let (profile, app, locks) = tokio::join!(get_current_profile(ctx), get_app_live(ctx, &first.slug), get_locks(ctx));
    let role = profile.as_ref().map(|p| p.role.as_str()).unwrap_or("");
    let is_beta = role == "beta" || role == "admin";
    let is_staff = role == "admin" || role == "moderator";
    let mut items = vec![NavItem::new("/", "Accueil").exact()];
    for a in &apps { items.push(NavItem::new(format!("/{}", a.slug), a.nom.clone())); }
    items.push(NavItem::new("/changelogs", "Changelogs"));
    items.push(NavItem::new("/news", "Actus"));
    items.push(NavItem::new("/roadmap", "Idées et roadmap"));
    items.push(NavItem::new("/help", "Aide"));
    items.push(NavItem { href: "/beta".into(), label: "Bêtas".into(), exact: false, disabled: !is_beta, notice: "Zone réservée aux bêta-testeurs. Connecte-toi puis postule depuis ton profil.".into() });
    let admin_label = if role == "admin" { "Admin" } else { "Modération" };
    let dl_label = match &app { Some(a) => format!("Télécharger la v{}", a.version), None => "Télécharger".to_string() };
    let mut actions: Vec<NavAction> = vec![];
    if is_staff { actions.push(NavAction { href: "/admin".into(), label: admin_label.into(), kind: "admin", locked: false }); }
    actions.push(if profile.is_some() { NavAction { href: "/dashboard".into(), label: "Profil".into(), kind: "plain", locked: false } } else { NavAction { href: "/login".into(), label: "Connexion".into(), kind: "plain", locked: false } });
    actions.push(NavAction { href: format!("/{}/download", first.slug), label: dl_label.clone(), kind: "primary", locked: locks.stable_dl });
    html! {
        header class="topbar" {
            a href="/" class="brand site-brand" {
                (logo("brand-logo", None))
                span { span class="brand-name" { "Skript Draft" } span class="brand-sub" { "Hub & releases" } }
            }
            div class="rb-tab-host" { (tab_bar(&items, "Navigation principale", path)) }
            span class="spacer" {}
            div class="nav-actions" {
                @if is_staff { a href="/admin" class="top-btn admin-flow" { (admin_label) } }
                @if profile.is_some() { a href="/dashboard" class="top-btn" { "Profil" } } @else { a href="/login" class="top-btn" { "Connexion" } }
                @if locks.stable_dl {
                    span class="top-btn ai-top-btn is-locked" aria-disabled="true" title="Temporairement indisponible" { (dl_label) }
                } @else {
                    a class="top-btn ai-top-btn" href=(format!("/{}/download", first.slug)) { (dl_label) }
                }
            }
            (mobile_nav(&items, &actions))
        }
    }
}

fn announcement_bar(list: &[crate::sb::Announcement]) -> Markup {
    if list.is_empty() { return html! {}; }
    html! {
        div class="ann-stack" role="region" aria-label="Annonces importantes" data-ann {
            @for a in list {
                @let icon = match a.level.as_str() { "high" => "🚨", "medium" => "⚠️", "special" => "📣", _ => "ℹ️" };
                div class=(format!("ann ann-{}", a.level)) role=(if a.level == "high" { "alert" } else { "status" }) data-ann-id=(a.id) data-ann-level=(a.level) {
                    span class="ann-icon" aria-hidden="true" { (icon) }
                    div class="ann-text" {
                        @if !a.title.is_empty() { b { (a.title) " " } }
                        span { (a.message) }
                        small { " · jusqu’au " (fmt_date_time(Some(&a.ends_at))) }
                    }
                    @if a.level != "high" { button type="button" class="ann-x" aria-label="Masquer cette annonce" { "×" } }
                }
            }
        }
    }
}

fn ban_screen(profile: &Profile) -> Markup {
    html! {
        section class="panel ban-screen" {
            div class="ban-icon" aria-hidden="true" { "⛔" }
            h1 { "Compte suspendu" }
            p class="lead" { (ban_message(profile)) }
            p class="muted" { "Tu n’as accès ni à ton profil ni au reste du site pendant la durée de la sanction. Si tu penses qu’il s’agit d’une erreur, tu peux écrire aux administrateurs." }
            div class="ac-actions" style="justify-content:center" {
                a href="/appeal" class="btn btn-primary" { "Contester mon bannissement" }
                form action="/actions/logout" method="post" { button type="submit" class="btn" { "Se déconnecter" } }
            }
        }
    }
}

/// Notification flottante (composant Flash) : rendue côté navigateur par public/js/app.js
pub fn flash(ok: Option<&str>, error: Option<&str>) -> Markup {
    if ok.unwrap_or("").is_empty() && error.unwrap_or("").is_empty() { return html! {}; }
    html! { template data-flash data-ok=(ok.unwrap_or("")) data-error=(error.unwrap_or("")) {} }
}

// ---------------------------------------------------------------- page complète
pub struct Page { pub title: Option<String>, pub description: Option<String>, pub status: StatusCode, pub body: Markup }
impl Page {
    pub fn new(body: Markup) -> Self { Page { title: None, description: None, status: StatusCode::OK, body } }
    pub fn titled(title: impl Into<String>, body: Markup) -> Self { Page { title: Some(title.into()), description: None, status: StatusCode::OK, body } }
}

pub async fn render(ctx: &Ctx, page: Page) -> Response {
    let path = ctx.path();
    let first = get_all_logiciels()[0];
    let profile = get_current_profile(ctx).await;
    let banned = is_banned(profile.as_ref());
    let announcements = get_active_announcements(ctx, profile.as_ref().map(|p| p.role.as_str())).await;
    let title = match &page.title { Some(t) => format!("{t} | Skript Draft"), None => DEFAULT_TITLE.to_string() };
    let desc = page.description.clone().unwrap_or_else(|| DEFAULT_DESC.to_string());
    let top = if banned { html! {} } else { topbar(ctx, &path).await };
    let doc = html! {
        (DOCTYPE)
        html lang="fr" data-bg="mesh" data-anim="on" data-anim-level="lively" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) }
                meta name="description" content=(desc);
				link rel="icon" href="/icon.svg" type="image/svg+xml";
                link rel="preconnect" href="https://fonts.googleapis.com";
                link rel="preconnect" href="https://fonts.gstatic.com" crossorigin;
                link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@100..900&display=swap";
                style { (PreEscaped("html{--font-inter:'Inter'}")) }
                link rel="stylesheet" href=(format!("/assets/app-ui.css?v={SITE_VERSION}"));
                link rel="stylesheet" href=(format!("/assets/site.css?v={SITE_VERSION}"));
                link rel="stylesheet" href=(format!("/assets/account.css?v={SITE_VERSION}"));
                script { (PreEscaped(THEME_INIT)) }
            }
            body {
                (announcement_bar(&announcements))
                @if banned {
                    div class="site" {
                        header class="topbar" {
                            span class="brand site-brand" { (logo("brand-logo", None)) span { span class="brand-name" { "Skript Draft" } } }
                            span class="spacer" {}
                            form action="/actions/logout" method="post" { button type="submit" class="top-btn" { "Se déconnecter" } }
                        }
                        main { @if path.starts_with("/appeal") { (page.body) } @else { (ban_screen(profile.as_ref().unwrap())) } }
                    }
                } @else {
                    div class="site" {
                        (top)
                        main { (page.body) }
                        footer class="panel foot" {
                            span { "© 2026 Skript Draft · v" (SITE_VERSION) }
                            nav {
                                a href="/changelogs" { "Changelogs" }
                                a href="/news" { "Actualités" }
                                a href="/roadmap" { "Idées et roadmap" }
                                a href="/help" { "Aide" }
                                a href=(format!("/{}/archives", first.slug)) { "Releases" }
                                a href="/bug" { "Signaler un bug" }
                            }
                        }
                    }
                }
                script src=(format!("/js/app.js?v={SITE_VERSION}")) defer {}
                script src=(format!("/js/forms.js?v={SITE_VERSION}")) defer {}
            }
        }
    };
    let mut res = (page.status, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], doc.into_string()).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, "private, no-cache, no-store, max-age=0, must-revalidate".parse().unwrap());
    res
}

pub async fn not_found(ctx: &Ctx) -> Response {
    let body = html! {
        section class="panel hero" {
            h1 { span class="grad-text" { "404" } }
            p class="lead" { "Cette page n’existe pas." }
            a href="/" class="top-btn lg primary" { "Retour à l’accueil" }
        }
    };
    render(ctx, Page { title: None, description: None, status: StatusCode::NOT_FOUND, body }).await
}
