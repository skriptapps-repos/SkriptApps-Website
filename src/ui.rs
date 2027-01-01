//! Mise en page globale (src/app/layout.js) et composants serveur : Topbar, TabBar, MobileNav, Logo, DlLink, UnsignedNote…
use crate::act::{ban_message, is_banned};
use crate::announcements::get_active_announcements;
use crate::app_data::{get_all_apps_live, LiveApp};
use crate::config::SITE_VERSION;
use crate::ctx::Ctx;
use crate::data::{pl, CATEGORIES};
use crate::format::fmt_date_time;
use crate::locks::get_app_locks;
use crate::sb::{get_current_profile, Profile};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::{html, Markup, PreEscaped, DOCTYPE};

pub const DEFAULT_TITLE: &str = "Skript Apps — La suite bureautique locale";
pub const DEFAULT_DESC: &str = "Skript Apps : une suite d’applications bureautiques et productives 100 % locales — traitement de texte, tableur, présentations, tâches, mémorisation, IA… De nouvelles applications arrivent régulièrement.";

// Applique le thème enregistré (ou celui du système) avant l'affichage, pour éviter tout flash
const THEME_INIT: &str = "try{var m=localStorage.getItem('skript-mode');if(!m&&matchMedia('(prefers-color-scheme: dark)').matches)m='dark';if(m)document.documentElement.dataset.mode=m}catch(e){}";

// ---------------------------------------------------------------- petits composants
pub fn logo(class: &str, size: Option<&str>) -> Markup {
    let style = size.map(|s| format!("width:{s};height:{s}"));
    html! { img class=(class) src="/icon.svg" alt="Logo Skript Apps" width="512" height="512" decoding="async" style=[style]; }
}

/// Icône d'une application (fichier dans /icons/) ; `<img>` pour éviter les conflits d'identifiants entre les 23 SVG
pub fn app_icon(a: &crate::data::Logiciel, class: &str, size: Option<&str>) -> Markup {
    let style = size.map(|s| format!("width:{s};height:{s}"));
    html! { img class=(class) src=(a.icon_src()) alt=(format!("Icône de {}", a.nom)) width="512" height="512" loading="lazy" decoding="async" style=[style]; }
}

pub fn chev() -> Markup {
    PreEscaped(r#"<svg class="chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"></path></svg>"#.to_string())
}

fn shield() -> Markup {
    PreEscaped(r#"<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 3v5c0 5-3.4 8.4-8 10-4.6-1.6-8-5-8-10V6l8-3z"></path><path d="M12 8v4.5M12 15.5v.01"></path></svg>"#.to_string())
}

/// variant « full » : encadré complet · « short » : une ligne
pub fn unsigned_note(full: bool, nom: &str) -> Markup {
    if full {
        html! {
            aside class="note" role="note" {
                (shield())
                div {
                    strong { "Application non signée numériquement" }
                    p {
                        (nom) " n’est pas signée numériquement : au lancement, Windows peut afficher le message « Windows a protégé votre ordinateur ». C’est normal. Clique alors sur " b { "Informations complémentaires" } ", puis sur " b { "Exécuter quand même" } "."
                    }
                }
            }
        }
    } else {
        html! {
            p class="note-s" {
                (shield())
                span { "Applications non signées : si Windows affiche « Windows a protégé votre ordinateur », clique sur " b { "Informations complémentaires" } " puis sur " b { "Exécuter quand même" } "." }
            }
        }
    }
}

/// Bouton / lien de téléchargement qui se grise quand l'administrateur a bloqué la fonction
pub fn dl_link(href: &str, locked: bool, class: &str, internal: bool, children: Markup) -> Markup {
    let live = format!("{class} dl-btn");
    if locked {
        html! { span class=(format!("{class} is-locked")) aria-disabled="true" title="Temporairement indisponible" { (children) } }
    } else if internal {
        html! { a class=(live) href=(href) { (children) } }
    } else {
        html! { a class=(live) href=(href) rel="noopener noreferrer" { (children) } }
    }
}

pub fn style_i(i: usize) -> String { format!("--i:{i}") }

// ---------------------------------------------------------------- navigation
#[derive(Clone)]
pub struct NavChild { pub href: String, pub label: String, pub icon: String, pub soon: bool, pub beta: bool, pub badge: Option<&'static str>, pub cat: String }
#[derive(Clone)]
pub struct NavItem { pub href: String, pub label: String, pub exact: bool, pub disabled: bool, pub notice: String, pub menu: bool, pub prefixes: Vec<String>, pub children: Vec<NavChild> }
impl NavItem {
    pub fn new(href: impl Into<String>, label: impl Into<String>) -> Self { NavItem { href: href.into(), label: label.into(), exact: false, disabled: false, notice: String::new(), menu: false, prefixes: vec![], children: vec![] } }
    pub fn exact(mut self) -> Self { self.exact = true; self }
}
#[derive(Clone)]
pub struct NavAction { pub href: String, pub label: String, pub kind: &'static str, pub locked: bool }

fn is_active(i: &NavItem, path: &str) -> bool {
    !i.disabled && ((if i.exact { path == i.href } else { path == i.href || path.starts_with(&format!("{}/", i.href)) }) || i.prefixes.iter().any(|p| path.starts_with(p.as_str())))
}

pub fn tab_bar(items: &[NavItem], label: &str, path: &str) -> Markup {
    let active = items.iter().position(|i| is_active(i, path));
    html! {
        nav class="rb-tabs" aria-label=(label) data-tabbar {
            span class="rb-pill" style="width:0px;opacity:0;transform:translateX(-3px);transition:none" {}
            @for (n, i) in items.iter().enumerate() {
                @if i.disabled {
                    button type="button" class="rb-tab is-disabled" aria-disabled="true" data-notice=(if i.notice.is_empty() { "Indisponible pour le moment." } else { i.notice.as_str() }) { (i.label) span class="rb-dot" aria-hidden="true" {} }
                } @else if i.menu {
                    button type="button" class=(if Some(n) == active { "rb-tab on" } else { "rb-tab" }) data-apps-toggle aria-haspopup="true" aria-expanded="false" aria-controls="apps-menu" { (i.label) (chev()) }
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
    serde_json::Value::Array(items.iter().map(|i| serde_json::json!({ "href": i.href, "label": i.label, "exact": i.exact, "disabled": i.disabled, "notice": i.notice, "prefixes": i.prefixes,
        "children": i.children.iter().map(|c| serde_json::json!({ "href": c.href, "label": c.label, "icon": c.icon, "soon": c.soon, "beta": c.beta, "badge": c.badge, "cat": c.cat })).collect::<Vec<_>>() })).collect()).to_string()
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

/// Panneau du menu « Applications » : toutes les applications de la suite, groupées par catégorie
fn apps_menu(apps: &[LiveApp]) -> Markup {
    html! {
        div class="apps-menu" id="apps-menu" data-apps-menu hidden {
            div class="am-grid" {
                @for c in CATEGORIES.iter() {
                    div class="am-col" {
                        h4 { (c.nom) }
                        @for a in apps.iter().filter(|a| a.categorie == c.id) {
                            a class="am-item" href=(format!("/{}", a.slug)) style=(format!("--app:{}", a.couleurs.accent)) {
                                (app_icon(a, "am-ico", None))
                                span class="am-txt" { span class="am-name" { (a.court) } span class="am-eq" { (a.equivalent) } }
                                @if let Some(b) = a.fresh_label() { span class="am-tag beta" { (b) } } @else if a.released() { span class="am-tag ok" { "Disponible" } } @else if a.is_beta() { span class="am-tag beta" { "Bêta" } } @else { span class="am-tag" { "Bientôt" } }
                            }
                        }
                    }
                }
            }
            div class="am-foot" {
                @let rel = apps.iter().filter(|a| a.released()).count();
                @let bet = apps.iter().filter(|a| a.is_beta()).count();
                span class="muted small" {
                    (rel) " " (pl(rel, "application disponible", "applications disponibles")) " sur " (apps.len())
                    @if bet > 0 { " · " (bet) " en bêta" }
                    " : les autres sont en projet."
                }
                a href="/apps" class="am-all" { "Voir toutes les applications →" }
            }
        }
    }
}

async fn topbar(ctx: &Ctx, path: &str) -> Markup {
    let (profile, apps) = tokio::join!(get_current_profile(ctx), get_all_apps_live(ctx));
    let role = profile.as_ref().map(|p| p.role.as_str()).unwrap_or("");
    let is_beta = role == "beta" || role == "admin";
    let is_staff = role == "admin" || role == "moderator";
    // bouton de téléchargement : l'application affichée si elle est sortie, sinon la dernière release publiée de la suite
    let seg = path.trim_start_matches('/').split('/').next().unwrap_or("");
    let target: Option<&LiveApp> = apps.iter().find(|a| a.slug == seg && a.released()).or_else(|| apps.iter().filter(|a| a.released()).max_by_key(|a| a.released_ms));
    let dl_locked = match target { Some(a) => get_app_locks(ctx, &a.slug).await.dl_stable, None => false };
    let mut apps_item = NavItem::new("/apps", "Applications");
    apps_item.menu = true;
    apps_item.prefixes = vec!["/skript-".to_string()];
    apps_item.children = apps.iter().map(|a| NavChild { href: format!("/{}", a.slug), label: a.nom.clone(), icon: a.icon_src(), soon: !a.released() && !a.is_beta(), beta: a.is_beta(),
        badge: a.fresh_label().or_else(|| a.is_beta().then_some("Bêta")),
        cat: CATEGORIES.iter().find(|c| c.id == a.categorie).map(|c| c.nom.to_string()).unwrap_or_default() }).collect();
    let mut items = vec![NavItem::new("/", "Accueil").exact(), apps_item];
    items.push(NavItem::new("/changelogs", "Changelogs"));
    items.push(NavItem::new("/news", "Actus"));
    items.push(NavItem::new("/roadmap", "Idées"));
    items.push(NavItem::new("/help", "Aide"));
    items.push(NavItem::new("/bug", "Signaler un bug"));
    let mut beta = NavItem::new("/beta", "Bêtas");
    beta.disabled = !is_beta;
    beta.notice = "Zone réservée aux bêta-testeurs. Connecte-toi puis postule depuis ton profil.".into();
    items.push(beta);
    let admin_label = if role == "admin" { "Admin" } else { "Modération" };
    let (dl_label, dl_href) = match target {
        Some(a) => (format!("Télécharger {} v{}", a.court, a.version), format!("/{}/download", a.slug)),
        None => ("Découvrir les apps".to_string(), "/apps".to_string()),
    };
    let mut actions: Vec<NavAction> = vec![];
    if is_staff { actions.push(NavAction { href: "/admin".into(), label: admin_label.into(), kind: "admin", locked: false }); }
    actions.push(if profile.is_some() { NavAction { href: "/dashboard".into(), label: "Profil".into(), kind: "plain", locked: false } } else { NavAction { href: "/login".into(), label: "Connexion".into(), kind: "plain", locked: false } });
    actions.push(NavAction { href: dl_href.clone(), label: dl_label.clone(), kind: "primary", locked: dl_locked });
    html! {
        header class="topbar" {
            a href="/" class="brand site-brand" {
                (logo("brand-logo", None))
                span { span class="brand-name" { "Skript Apps" } span class="brand-sub" { "La suite locale" } }
            }
            div class="rb-tab-host" { (tab_bar(&items, "Navigation principale", path)) }
            span class="spacer" {}
            div class="nav-actions" {
                @if is_staff { a href="/admin" class="top-btn admin-flow" { (admin_label) } }
                @if profile.is_some() { a href="/dashboard" class="top-btn" { "Profil" } } @else { a href="/login" class="top-btn" { "Connexion" } }
                @if dl_locked {
                    span class="top-btn ai-top-btn is-locked" aria-disabled="true" title="Temporairement indisponible" { (dl_label) }
                } @else {
                    a class="top-btn ai-top-btn" href=(dl_href) { (dl_label) }
                }
            }
            (mobile_nav(&items, &actions))
            (apps_menu(&apps))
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
    let profile = get_current_profile(ctx).await;
    let banned = is_banned(profile.as_ref());
    let announcements = get_active_announcements(ctx, profile.as_ref().map(|p| p.role.as_str())).await;
    let title = match &page.title { Some(t) => format!("{t} | Skript Apps"), None => DEFAULT_TITLE.to_string() };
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
                            span class="brand site-brand" { (logo("brand-logo", None)) span { span class="brand-name" { "Skript Apps" } } }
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
                            span { "© " (current_year()) " Skript Apps · v" (SITE_VERSION) }
                            nav {
                                a href="/apps" { "Applications" }
                                a href="/changelogs" { "Changelogs" }
                                a href="/news" { "Actualités" }
                                a href="/roadmap" { "Idées" }
                                a href="/help" { "Aide" }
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

/// Année en cours à Paris : le pied de page change tout seul au 1er janvier.
fn current_year() -> i32 {
    use chrono::Datelike;
    chrono::Utc::now().with_timezone(&chrono_tz::Europe::Paris).year()
}
