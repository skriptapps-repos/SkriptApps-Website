//! Pages publiques de l'appli : /, /[slug], /[slug]/latest, /download, /changelogs, /archives
use crate::app_data::{get_all_apps_live, get_app_live, LiveApp};
use crate::ctx::Ctx;
use crate::data::{describe_version, Section};
use crate::locks::get_locks;
use crate::screens::{get_screenshots, Shot};
use crate::ui::*;
use axum::response::Response;
use maud::{html, Markup};

// ---------------------------------------------------------------- composants
pub fn gallery(shots: &[Shot]) -> Markup {
    html! {
        div class="shots" data-gallery {
            @for (i, s) in shots.iter().enumerate() {
                button type="button" class="shot" style=(style_i(i)) aria-label=(format!("Agrandir : {}", s.caption)) data-src=(s.src) data-alt=(s.alt) data-caption=(s.caption) {
                    img src=(s.src) alt=(s.alt) loading="lazy";
                    span { (s.caption) }
                }
            }
        }
    }
}

fn category_block(s: &Section, key: &str, open: bool, style: Option<String>) -> Markup {
    html! {
        section class=(format!("cat cat-{}{}", s.kind, if open { " open" } else { "" })) style=[style] data-cat=(key) {
            button type="button" class="cat-head" aria-expanded=(if open { "true" } else { "false" }) {
                span class="cat-dot" {}
                span class="cat-label" { (s.label) }
                span class="cat-count" { (s.items.len()) }
                (chev())
            }
            div class="acc" inert[!open] { div { ul class="ticks cat-list" { @for t in &s.items { li { (t) } } } } }
        }
    }
}

fn latest_notes(sections: &[Section]) -> Markup {
    let all_open = true;
    html! {
        div class="cl-tools" data-acc-tools="cats" {
            span class="muted small" { (sections.len()) " catégories" }
            button type="button" class="btn" data-toggle-all { (if all_open { "Tout replier" } else { "Tout déplier" }) }
        }
        div class="stack" data-acc-root="cats" {
            @for (i, s) in sections.iter().enumerate() { (category_block(s, &s.kind, true, Some(style_i(i)))) }
        }
    }
}

fn changelog_list(slug: &str, app: &LiveApp, dl_all: bool, dl_old: bool) -> Markup {
    let versions = &app.versions;
    let all_open = versions.len() == 1; // un seul onglet ouvert au départ : « Tout replier » seulement s'il n'y a qu'une version
    html! {
        div class="cl-tools" data-acc-tools="versions" {
            span class="muted small" { (versions.len()) " versions" }
            button type="button" class="btn" data-toggle-all { (if all_open { "Tout replier" } else { "Tout déplier" }) }
        }
        div class="stack" data-acc-root="versions" {
            @for (i, v) in versions.iter().enumerate() {
                @let is_open = i == 0;
                article style=(style_i(i)) class=(format!("cl-entry{}{}", if i == 0 { " current" } else { "" }, if is_open { " open" } else { "" })) data-v=(v.version) {
                    button type="button" class="cl-head" aria-expanded=(if is_open { "true" } else { "false" }) {
                        span class=(format!("badge{}", if i == 0 { " current-ver" } else { "" })) { "v" (v.version) }
                        span class="badge" { (v.nom) }
                        span class="muted small" { (v.date) }
                        (chev())
                        strong class="cl-title" { (v.titre) }
                    }
                    div class="acc" inert[!is_open] {
                        div {
                            div class="acc-in" {
                                @for s in &v.sections { (category_block(s, &format!("{}:{}", v.version, s.kind), true, None)) }
                                div class="cl-foot" {
                                    @let lock = if i == 0 { dl_all } else { dl_all || dl_old };
                                    @if lock {
                                        span class="btn btn-primary is-locked" aria-disabled="true" title="Temporairement indisponible" { "Télécharger cette version" }
                                    } @else {
                                        a class="btn btn-primary" href=(format!("/{slug}/archives#v{}", v.version)) { "Télécharger cette version" }
                                    }
                                    (unsigned_note(false))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- /
pub async fn home(ctx: &Ctx) -> Response {
    let apps = get_all_apps_live(ctx).await;
    let locks = get_locks(ctx).await;
    let hero = &apps[0];
    let shot = get_screenshots(Some(&hero.screenshots_version)).into_iter().next();
    let body = html! {
        div class="page-in" {
            section class="panel hero" {
                (logo("hero-logo", None))
                a href=(format!("/{}/latest", hero.slug)) class="badge current-ver" { "Dernière version : v" (hero.version) ", le " (hero.date_version) }
                h1 { span class="grad-text" { (hero.nom) } }
                p class="lead" { (hero.slogan) }
                p class="sub" { (hero.description) }
                div class="row" {
                    (dl_link(&format!("/{}/download", hero.slug), locks.stable_dl, "top-btn lg ai-top-btn", true, html! { "Télécharger pour Windows" }))
                    a href=(format!("/{}", hero.slug)) class="top-btn lg" { "Découvrir le logiciel" }
                }
                (unsigned_note(false))
                div class="row" { @for p in &hero.plateformes { span class="badge" { (p) } } }
                @if let Some(s) = &shot { img class="hero-shot" src=(s.src) alt=(s.alt); }
            }
            h2 class="sec-title" { "Nos applications" }
            div class="stack" {
                @for app in &apps {
                    article class="cl-entry app-card" style="--i:2" {
                        (logo("card-logo", None))
                        div class="grow" {
                            strong { (app.nom) } " " span class="badge" { "v" (app.version) }
                            p class="muted" { (app.description) }
                        }
                        div class="file-btns" {
                            a class="btn" href=(format!("/{}", app.slug)) { "Présentation" }
                            a class="btn" href=(format!("/{}/changelogs", app.slug)) { "Nouveautés" }
                            (dl_link(&format!("/{}/download", app.slug), locks.stable_dl, "btn btn-primary", true, html! { "Télécharger" }))
                        }
                        (unsigned_note(false))
                    }
                }
            }
        }
    };
    render(ctx, Page::new(body)).await
}

// ---------------------------------------------------------------- /[slug]/… (layout + onglets)
async fn app_shell(ctx: &Ctx, slug: &str, title: Option<String>, desc: Option<String>, inner: Markup, app: &LiveApp) -> Response {
    let path = ctx.path();
    let items = vec![
        NavItem::new(format!("/{slug}"), "Présentation").exact(),
        NavItem::new(format!("/{slug}/latest"), "Dernière version").exact(),
        NavItem::new(format!("/{slug}/download"), "Télécharger").exact(),
        NavItem::new(format!("/{slug}/changelogs"), "Changelogs").exact(),
        NavItem::new(format!("/{slug}/archives"), "Anciennes versions").exact(),
    ];
    let body = html! {
        section class="panel app-head" {
            div class="app-head-top" {
                (logo("app-logo", None))
                div class="grow" { h1 { span class="brand-name big" { (app.nom) } } p class="muted" { (app.slogan) } }
                span class="badge current-ver" { "Dernière version : v" (app.version) }
            }
            div class="badges" { @for p in &app.plateformes { span class="badge" { (p) } } }
            (tab_bar(&items, &format!("Navigation {}", app.nom), &path))
        }
        div class="page-in" { (inner) }
    };
    render(ctx, Page { title, description: desc, status: axum::http::StatusCode::OK, body }).await
}

pub async fn presentation(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let shots = get_screenshots(Some(&app.screenshots_version));
    let (intro, rest) = app.presentation.split_first().unwrap();
    let inner = html! {
        section class="panel feat intro" { h2 { (intro.titre) } p { (intro.contenu) } }
        @if !shots.is_empty() { h2 class="sec-title" { "Aperçu de l’application" } (gallery(&shots)) }
        div class="grid" {
            @for (i, s) in rest.iter().enumerate() {
                section style=(style_i(i)) class="panel feat" {
                    h2 { (s.titre) } p { (s.contenu) }
                    @if let Some(pts) = &s.points { ul class="ticks" { @for p in pts { li { (p) } } } }
                }
            }
        }
    };
    let t = format!("{} — Présentation", app.nom);
    app_shell(ctx, slug, Some(t), Some(app.description.clone()), inner, &app).await
}

pub async fn latest(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let v = &app.versions[0];
    let locks = get_locks(ctx).await;
    let shots = get_screenshots(Some(&app.screenshots_version));
    let inner = html! {
        section class="panel latest-head" {
            span class="badge current-ver" { "Dernière version" }
            h2 { (v.titre) }
            p class="muted small" { "Version " (v.version) ", " (v.nom) ", publiée le " (v.date) }
            p class="lead" { (describe_version(v)) }
            div class="stats" { @for s in &v.sections { span class=(format!("stat cat-{}", s.kind)) { (s.items.len()) " " (s.label.to_lowercase()) } } }
            div class="file-btns" {
                (dl_link(&format!("/{slug}/download"), locks.stable_dl, "top-btn ai-top-btn", true, html! { "Télécharger la " (v.version) }))
                a class="btn" href=(format!("/{slug}/changelogs")) { "Voir tout l’historique" }
            }
            (unsigned_note(false))
        }
        @if !shots.is_empty() {
            h2 class="sec-title" { (if app.screenshots_version == v.version { format!("Aperçu de la version {}", v.version) } else { "Aperçu de l’application".to_string() }) }
            (gallery(&shots))
        }
        h2 class="sec-title" { "Ce qui change" }
        (latest_notes(&v.sections))
    };
    app_shell(ctx, slug, Some("Dernière version".into()), None, inner, &app).await
}

pub async fn download(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let v = &app.versions[0];
    let locks = get_locks(ctx).await;
    let inner = html! {
        section class="panel dl-head" {
            div { h2 { "Version " (v.version) } p class="muted" { "Publiée le " (v.date) } }
            span class="badge current-ver" { "Actuelle" }
        }
        div class="stack" {
            article class="cl-entry os" {
                div { h3 { "Windows" } span class="muted small" { (app.architecture) } }
                div class="file-btns" {
                    (dl_link(&v.setup.url, locks.stable_dl, "btn btn-primary", false, html! { "Installateur" }))
                    @if let Some(p) = &v.portable { (dl_link(&p.url, locks.stable_dl, "btn", false, html! { "Version portable" })) }
                }
            }
        }
        @if locks.stable_dl { p class="ac-warn" role="status" { "⛔ Les téléchargements sont temporairement désactivés." } }
        (unsigned_note(true))
        p class="muted small" { "Une autre version ? Consulte les " a class="link-btn" href=(format!("/{}/archives", app.slug)) { "anciennes versions" } "." }
    };
    app_shell(ctx, slug, Some("Télécharger".into()), None, inner, &app).await
}

pub async fn archives(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let locks = get_locks(ctx).await;
    let inner = html! {
        (unsigned_note(true))
        div class="stack" {
            @for (i, v) in app.versions.iter().enumerate() {
                @let locked = if i == 0 { locks.stable_dl } else { locks.old_dl };
                article id=(format!("v{}", v.version)) style=(style_i(i)) class=(format!("cl-entry{}", if i == 0 { " current" } else { "" })) {
                    div class="ar-top" {
                        strong class="ar-title" { "Version " (v.version) }
                        span class="badge" { (v.nom) }
                        @if i == 0 { span class="badge current-ver" { "Actuelle" } }
                        span class="muted small" { (v.date) }
                    }
                    p class="ar-note" { (v.titre) }
                    div class="file-btns" {
                        (dl_link(&v.setup.url, locked, "chip", false, html! { "Installateur (.exe)" }))
                        @if let Some(p) = &v.portable { (dl_link(&p.url, locked, "chip", false, html! { "Portable (.exe)" })) }
                    }
                }
            }
        }
    };
    app_shell(ctx, slug, Some("Anciennes versions".into()), None, inner, &app).await
}

pub async fn app_changelogs(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let locks = get_locks(ctx).await;
    let inner = changelog_list(slug, &app, locks.stable_dl, locks.old_dl);
    app_shell(ctx, slug, Some("Changelogs".into()), None, inner, &app).await
}
