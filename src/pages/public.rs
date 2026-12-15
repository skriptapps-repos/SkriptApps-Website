//! Pages publiques : / (Skript Apps), /apps, /[slug] (présentation d'une application) et /[slug]/latest, /download, /changelogs, /archives
use crate::app_data::{get_all_apps_live, get_app_live, LiveApp};
use crate::ctx::Ctx;
use crate::data::{apps_of, describe_version, Logiciel, Section, CATEGORIES};
use crate::locks::get_app_locks;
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
                                    (unsigned_note(false, &app.nom))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- thème d'une application
/// Variables CSS tirées de l'icône de l'application (voir `.app-themed` dans site.css)
pub fn theme_style(a: &Logiciel) -> String {
    format!("--app-accent:{};--app-accent2:{};--app-fond:linear-gradient(135deg,{})", a.couleurs.accent, a.couleurs.accent2, a.couleurs.fond.join(","))
}

fn status_badge(app: &LiveApp) -> Markup {
    html! { @if app.released() { span class="badge current-ver" { "Disponible" } } @else { span class="badge soon-badge" { "Pas encore sortie" } } }
}

/// Carte d'une application (accueil et catalogue)
fn app_card(app: &LiveApp, locked: bool, i: usize) -> Markup {
    html! {
        article class="app-tile app-themed" style=(format!("{};{}", theme_style(app), style_i(i))) {
            div class="tile-top" {
                (app_icon(app, "tile-ico", None))
                div class="tile-id" {
                    strong class="tile-name" { (app.nom) }
                    span class="muted small" { (app.ext) @if !app.equivalent.is_empty() { " · alternative à " (app.equivalent) } }
                }
            }
            p class="tile-slogan" { (app.slogan) }
            div class="tile-foot" {
                (status_badge(app))
                @if app.released() { span class="badge" { "v" (app.version) } }
                span class="grow" {}
                a class="btn" href=(format!("/{}", app.slug)) { "Présentation" }
                @if app.released() { (dl_link(&format!("/{}/download", app.slug), locked, "btn btn-primary", true, html! { "Télécharger" })) }
            }
        }
    }
}

// ---------------------------------------------------------------- /
const AVANTAGES: [(&str, &str); 5] = [
    ("Une identité unifiée", "Toutes les applications partagent la même interface moderne en verre dépoli, les mêmes thèmes (clair, sombre, AMOLED) et des raccourcis clavier personnalisables : aucun temps d’adaptation d’un logiciel à l’autre."),
    ("Zéro abonnement, confidentialité totale", "Vos données restent sur votre ordinateur ou votre clé USB, dans des fichiers autonomes (.sk…). Aucune télémétrie, aucun compte obligatoire, aucune restriction d’administrateur."),
    ("Des applications qui travaillent ensemble", "Elles communiquent sans passer par internet : un graphique de Matrix ou un schéma de Sketch s’intègre dans Draft ou Board, les réponses d’un Form s’analysent dans Matrix, les annotations de Lens nourrissent Base…"),
    ("Un assistant IA centralisé", "Une seule clé API chiffrée localement, partagée via Skript Hub, permet à l’IA d’agir dans chaque logiciel : rédiger dans Draft, générer des formules dans Matrix, structurer des diapositives dans Board, créer des paquets dans Deck."),
    ("Portable et léger", "Installation classique sur le disque système ou version portable sur clé USB. La suite est modulaire (on n’installe que les apps utiles) et fonctionne entièrement hors-ligne."),
];

fn category_sections(apps: &[LiveApp], locks_dl: &[(String, bool)]) -> Markup {
    html! {
        @for c in CATEGORIES.iter() {
            @let list = apps.iter().filter(|a| a.categorie == c.id).collect::<Vec<_>>();
            @if !list.is_empty() {
                section class="cat-sec" id=(format!("cat-{}", c.id)) {
                    div class="cat-sec-head" { h3 { (c.nom) } p class="muted small" { (c.desc) } }
                    div class="tiles" {
                        @for (i, a) in list.iter().enumerate() {
                            @let locked = locks_dl.iter().find(|x| x.0 == a.slug).map(|x| x.1).unwrap_or(false);
                            (app_card(a, locked, i))
                        }
                    }
                }
            }
        }
    }
}

async fn download_locks(ctx: &Ctx, apps: &[LiveApp]) -> Vec<(String, bool)> {
    let mut v = vec![];
    for a in apps { v.push((a.slug.clone(), get_app_locks(ctx, &a.slug).await.dl_stable)); }
    v
}

pub async fn home(ctx: &Ctx) -> Response {
    let apps = get_all_apps_live(ctx).await;
    let dls = download_locks(ctx, &apps).await;
    let released: Vec<&LiveApp> = apps.iter().filter(|a| a.released()).collect();
    let total = apps.len();
    let soon = total - released.len();
    let hero = released.first().copied();
    let hero_locked = hero.map(|h| dls.iter().find(|x| x.0 == h.slug).map(|x| x.1).unwrap_or(false)).unwrap_or(false);
    let shot = hero.and_then(|h| get_screenshots(Some(&h.screenshots_version)).into_iter().next());
    let body = html! {
        div class="page-in" {
            section class="panel hero suite-hero" {
                (logo("hero-logo", None))
                span class="badge soon-badge" { "Suite en construction · " (released.len()) " application sur " (total) " disponible" }
                h1 { span class="grad-text" { "Skript Apps" } }
                p class="lead" { "La suite bureautique et productive 100 % locale." }
                p class="sub" { "Traitement de texte, tableur, présentations, tâches, mémorisation, messagerie, retouche, montage, coffre-fort, IA… Une famille d’applications pour remplacer Word, Excel, PowerPoint et bien d’autres, sans abonnement, sans cloud et sans télémétrie." }
                div class="row" {
                    a href="#applications" class="top-btn lg ai-top-btn" { "Découvrir les " (total) " applications" }
                    @if let Some(h) = hero { (dl_link(&format!("/{}/download", h.slug), hero_locked, "top-btn lg", true, html! { "Télécharger " (h.nom) })) }
                }
                @if let Some(h) = hero { (unsigned_note(false, &h.nom)) }
                div class="suite-stats" {
                    div class="suite-stat" { b { (total) } span { "applications dans la suite" } }
                    div class="suite-stat ok" { b { (released.len()) } span { "disponible" @if released.len() > 1 { "s" } } }
                    div class="suite-stat" { b { (soon) } span { "pas encore sorties" } }
                }
                @if let Some(s) = &shot { img class="hero-shot" src=(s.src) alt=(s.alt); }
            }
            aside class="panel soon-note" role="note" {
                span class="soon-ico" aria-hidden="true" { "🚧" }
                div {
                    strong { "Tout n’est pas encore sorti" }
                    p { "Pour l’instant, seul " b { "Skript Draft" } " est codé et téléchargeable. Les " (soon) " autres applications sont en projet : leurs pages présentent ce qui est prévu, sans engagement de date, et le contenu peut évoluer d’ici leur sortie. Les avantages ci-dessous décrivent la suite complète une fois développée." }
                }
            }
            h2 class="sec-title" id="applications" { "Les applications de la suite" }
            (category_sections(&apps, &dls))
            h2 class="sec-title" { "Pourquoi Skript Apps ?" }
            div class="grid" {
                @for (i, (t, d)) in AVANTAGES.iter().enumerate() {
                    section style=(style_i(i)) class="panel feat" { h2 { (t) } p { (d) } }
                }
            }
            section class="panel follow" {
                h2 { "Suivre le projet" }
                p class="muted" { "Les nouvelles de la suite sont dans les actualités ; tu peux aussi proposer une idée pour n’importe quelle application." }
                div class="file-btns" {
                    a class="btn" href="/news" { "Actualités" }
                    a class="btn" href="/roadmap" { "Idées et roadmap" }
                    a class="btn" href="/changelogs" { "Changelogs" }
                }
            }
        }
    };
    render(ctx, Page::new(body)).await
}

// ---------------------------------------------------------------- /apps
pub async fn apps_catalog(ctx: &Ctx) -> Response {
    let apps = get_all_apps_live(ctx).await;
    let dls = download_locks(ctx, &apps).await;
    let nb = apps.iter().filter(|a| a.released()).count();
    let body = html! {
        div class="page-in" {
            section class="panel hero compact-hero" {
                h1 { span class="grad-text" { "Toutes les applications" } }
                p class="lead" { "Skript Apps réunit " (apps.len()) " applications. " (nb) " seulement " @if nb > 1 { "sont sorties" } @else { "est sortie" } " : " (apps.iter().filter(|a| a.released()).map(|a| a.nom.clone()).collect::<Vec<_>>().join(", ")) "." }
                p class="sub" { "Chaque application a sa propre page de présentation, aux couleurs de son icône. Les autres sont en projet." }
            }
            (category_sections(&apps, &dls))
            h2 class="sec-title" { "Récapitulatif" }
            div class="table-wrap" {
                table class="recap" {
                    thead { tr { th { "Application" } th { "Fichier" } th { "Remplace" } th { "Statut" } } }
                    tbody {
                        @for a in &apps {
                            tr style=(theme_style(a)) {
                                td { a class="recap-name" href=(format!("/{}", a.slug)) { (app_icon(a, "recap-ico", None)) (a.nom) } }
                                td { code { (a.ext) } }
                                td { (a.equivalent) }
                                td { (status_badge(a)) }
                            }
                        }
                    }
                }
            }
        }
    };
    render(ctx, Page::titled("Applications", body)).await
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
        div class="app-themed" style=(theme_style(app)) {
            section class="panel app-head" {
                div class="app-head-top" {
                    (app_icon(app, "app-logo", None))
                    div class="grow" {
                        h1 { span class="brand-name big" { (app.nom) } }
                        p class="muted" { (app.slogan) }
                    }
                    @if app.released() { span class="badge current-ver" { "Dernière version : v" (app.version) } } @else { span class="badge soon-badge" { "Pas encore sortie" } }
                }
                div class="badges" {
                    @if !app.ext.is_empty() { span class="badge" { "Fichiers " (app.ext) } }
                    @if !app.equivalent.is_empty() { span class="badge" { "Alternative à " (app.equivalent) } }
                    @for p in &app.plateformes { span class="badge" { (p) } }
                }
                @if app.released() {
                    (tab_bar(&items, &format!("Navigation {}", app.nom), &path))
                } @else {
                    div class="app-head-links" {
                        a class="btn" href=(format!("/{slug}")) { "Présentation" }
                        a class="btn" href=(format!("/roadmap?app={slug}")) { "💡 Proposer une idée" }
                        a class="btn" href="/apps" { "Toutes les applications" }
                    }
                }
            }
            div class="page-in" { (inner) }
        }
    };
    render(ctx, Page { title, description: desc, status: axum::http::StatusCode::OK, body }).await
}

/// Page affichée à la place de /latest, /download, /changelogs et /archives quand l'application n'est pas encore sortie
async fn not_released(ctx: &Ctx, slug: &str, app: &LiveApp, titre: &str) -> Response {
    let inner = html! {
        section class="panel soon-note big" role="note" {
            span class="soon-ico" aria-hidden="true" { "🚧" }
            div {
                strong { (app.nom) " n’est pas encore sortie" }
                p { "Il n’y a donc pas encore de " (titre.to_lowercase()) " pour cette application. Elle fait partie du projet Skript Apps, mais son développement n’est pas terminé et aucune date n’est annoncée." }
                div class="file-btns" {
                    a class="btn btn-primary" href=(format!("/{slug}")) { "Lire la présentation" }
                    a class="btn" href=(format!("/roadmap?app={slug}")) { "Proposer une idée" }
                    a class="btn" href="/news" { "Suivre les actualités" }
                }
            }
        }
    };
    app_shell(ctx, slug, Some(titre.to_string()), None, inner, app).await
}

pub async fn presentation(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    let shots = if app.released() { get_screenshots(Some(&app.screenshots_version)) } else { vec![] };
    let (intro, rest) = app.presentation.split_first().unwrap();
    let siblings: Vec<&Logiciel> = apps_of(&app.categorie).into_iter().filter(|a| a.slug != app.slug).collect();
    let draft_released = get_app_live(ctx, crate::data::DB_APP_SLUG).await.map(|d| d.released()).unwrap_or(false);
    let inner = html! {
        @if !app.released() {
            aside class="panel soon-note" role="note" {
                span class="soon-ico" aria-hidden="true" { "🚧" }
                div {
                    strong { "Pas encore sortie" }
                    p { (app.nom) " fait partie du projet Skript Apps mais n’est pas encore disponible. Cette page présente l’application telle qu’elle est prévue : les fonctionnalités peuvent évoluer d’ici sa sortie, et aucune date n’est annoncée." }
                    @if draft_released && app.slug != crate::data::DB_APP_SLUG { p class="muted small" { "En attendant, " a class="link-btn" href=(format!("/{}", crate::data::DB_APP_SLUG)) { "Skript Draft" } " est déjà disponible." } }
                }
            }
        }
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
        @if !siblings.is_empty() {
            h2 class="sec-title" { "Dans la même catégorie" }
            div class="sib-row" {
                @for o in &siblings {
                    a class="sib" href=(format!("/{}", o.slug)) style=(theme_style(o)) { (app_icon(o, "sib-ico", None)) span { strong { (o.nom) } span class="muted small" { (o.equivalent) } } }
                }
            }
        }
    };
    let t = format!("{} — Présentation", app.nom);
    app_shell(ctx, slug, Some(t), Some(app.description.clone()), inner, &app).await
}

pub async fn latest(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    if !app.released() { return not_released(ctx, slug, &app, "Dernière version").await; }
    let v = &app.versions[0];
    let locks = get_app_locks(ctx, slug).await;
    let shots = get_screenshots(Some(&app.screenshots_version));
    let inner = html! {
        section class="panel latest-head" {
            span class="badge current-ver" { "Dernière version" }
            h2 { (v.titre) }
            p class="muted small" { "Version " (v.version) ", " (v.nom) ", publiée le " (v.date) }
            p class="lead" { (describe_version(v)) }
            div class="stats" { @for s in &v.sections { span class=(format!("stat cat-{}", s.kind)) { (s.items.len()) " " (s.label.to_lowercase()) } } }
            div class="file-btns" {
                (dl_link(&format!("/{slug}/download"), locks.dl_stable, "top-btn ai-top-btn", true, html! { "Télécharger la " (v.version) }))
                a class="btn" href=(format!("/{slug}/changelogs")) { "Voir tout l’historique" }
            }
            (unsigned_note(false, &app.nom))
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
    if !app.released() { return not_released(ctx, slug, &app, "Téléchargement").await; }
    let v = &app.versions[0];
    let locks = get_app_locks(ctx, slug).await;
    let inner = html! {
        section class="panel dl-head" {
            div { h2 { "Version " (v.version) } p class="muted" { "Publiée le " (v.date) } }
            span class="badge current-ver" { "Actuelle" }
        }
        div class="stack" {
            article class="cl-entry os" {
                div { h3 { "Windows" } @if !app.architecture.is_empty() { span class="muted small" { (app.architecture) } } }
                div class="file-btns" {
                    (dl_link(&v.setup.url, locks.dl_stable, "btn btn-primary", false, html! { "Installateur" }))
                    @if let Some(p) = &v.portable { (dl_link(&p.url, locks.dl_stable, "btn", false, html! { "Version portable" })) }
                }
            }
        }
        @if locks.dl_stable { p class="ac-warn" role="status" { "⛔ Les téléchargements de cette application sont temporairement désactivés." } }
        (unsigned_note(true, &app.nom))
        p class="muted small" { "Une autre version ? Consulte les " a class="link-btn" href=(format!("/{}/archives", app.slug)) { "anciennes versions" } "." }
    };
    app_shell(ctx, slug, Some("Télécharger".into()), None, inner, &app).await
}

pub async fn archives(ctx: &Ctx, slug: &str) -> Response {
    let Some(app) = get_app_live(ctx, slug).await else { return not_found(ctx).await };
    if !app.released() { return not_released(ctx, slug, &app, "Anciennes versions").await; }
    let locks = get_app_locks(ctx, slug).await;
    let inner = html! {
        (unsigned_note(true, &app.nom))
        div class="stack" {
            @for (i, v) in app.versions.iter().enumerate() {
                @let locked = if i == 0 { locks.dl_stable } else { locks.dl_old };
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
    if !app.released() { return not_released(ctx, slug, &app, "Changelogs").await; }
    let locks = get_app_locks(ctx, slug).await;
    let inner = changelog_list(slug, &app, locks.dl_stable, locks.dl_old);
    app_shell(ctx, slug, Some("Changelogs".into()), None, inner, &app).await
}
