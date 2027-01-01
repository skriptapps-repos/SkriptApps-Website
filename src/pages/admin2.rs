//! /admin : onglets Bannissements, Annonces, Restrictions, Actualités, Bugs, Idées, Signalements, Forum d'aide
use crate::format::idea_closed;
use super::content::{jn, jo, jv};
use crate::components::*;
use crate::config::SUPABASE_URL;
use crate::ctx::Ctx;
use crate::format::*;
use crate::locks::{app_lock_key, APP_LOCK_DEFS, LOCK_DEFS};
use crate::ui::app_icon;
use crate::pc::describe_pc;
use crate::sb::{rest, Opts, Profile};
use crate::users::fetch_usernames;
use maud::{html, Markup};
use serde_json::Value;
use std::collections::HashMap;

/// Filtre par application (Bugs, Idées, Versions) : liens `/admin?tab=…&app=…`
pub fn admin_chips(tab: &str, current: &str, suite: bool) -> Markup {
    let mut list: Vec<(String, String)> = vec![];
    if suite { list.push(("suite".to_string(), "Suite (général)".to_string())); }
    list.extend(crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.court.clone())));
    app_chips(&format!("/admin?tab={tab}"), current, "Toutes les applications", &list)
}

fn app_name(slug: &str) -> String {
    if slug == "suite" { return "Suite".to_string(); }
    crate::data::get_logiciel_by_slug(slug).map(|a| a.nom.clone()).unwrap_or_else(|| slug.to_string())
}

fn hid(n: &str, v: &str) -> Markup { html! { input type="hidden" name=(n) value=(v); } }
fn jb(v: &Value, k: &str) -> bool { v.get(k).and_then(|x| x.as_bool()).unwrap_or(false) }
fn ids(v: &[Value], k: &str) -> Vec<Option<String>> { v.iter().map(|x| jo(x, k)).collect() }
fn nm<'a>(names: &'a HashMap<String, String>, id: &str) -> Option<&'a str> { names.get(id).map(|s| s.as_str()) }

// ---------------------------------------------------------------- Bannissements
fn ban_details(ban: Option<&Value>, names: &HashMap<String, String>, fallback: Option<&str>) -> Markup {
    let Some(b) = ban else { return html! { p class="muted small" { "Aucun détail enregistré (bannissement fait hors du site)" (match fallback { Some(f) if !f.is_empty() => format!(" · motif : {f}"), _ => String::new() }) "." } } };
    let shots: Vec<String> = b.get("screenshots").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    html! {
        div class="ac-ban-details" {
            p { b { "Banni par" } " " @if let Some(by) = jo(b, "banned_by") { (user_link(nm(names, &by), "")) } @else { "—" } " " b { "le" } " " (fmt_date_time_sec(Some(&jv(b, "created_at")))) }
            p { b { "Raison :" } " " (jv(b, "reason")) }
            p { b { "Durée :" } " " (if jb(b, "permanent") { "Définitif".to_string() } else { format!("jusqu’au {}", fmt_date_time_sec(Some(&jv(b, "banned_until")))) }) }
            @if let Some(d) = jo(b, "description") { p class="ac-quote" { (d) } }
            @if !shots.is_empty() { div class="ac-evidence-grid" { @for p in &shots { a href=(format!("{}/storage/v1/object/public/ban-evidence/{}", *SUPABASE_URL, p)) target="_blank" rel="noopener noreferrer" { img src=(format!("{}/storage/v1/object/public/ban-evidence/{}", *SUPABASE_URL, p)) alt="Preuve" class="ac-shot-preview" loading="lazy"; } } } }
        }
    }
}

pub async fn bans_tab(ctx: &Ctx) -> Markup {
    let now_iso = enc(&chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string());
    let (profiles_res, bans_res, appeals_res) = tokio::join!(
        rest(ctx, &format!("/profiles?select=*&or=(ban_permanent.eq.true,banned_until.gt.{now_iso})&limit=500"), Opts::default()),
        rest(ctx, "/bans?select=*&order=created_at.desc&limit=1000", Opts::default()),
        rest(ctx, "/ban_appeals?select=*&order=created_at.desc&limit=200", Opts::default()));
    let banned = profiles_res.rows::<Profile>();
    let bans = bans_res.rows::<Value>();
    let appeals = appeals_res.rows::<Value>();
    let mut all_ids: Vec<Option<String>> = banned.iter().map(|p| Some(p.id.clone())).collect();
    for b in &bans { all_ids.push(jo(b, "banned_by")); all_ids.push(jo(b, "user_id")); }
    for a in &appeals { all_ids.push(jo(a, "user_id")); all_ids.push(jo(a, "handled_by")); }
    let names = fetch_usernames(ctx, &all_ids).await;
    let ban_by_id: HashMap<String, &Value> = bans.iter().map(|b| (jv(b, "id"), b)).collect();
    let active_ban = |uid: &str| bans.iter().find(|b| jv(b, "user_id") == uid && jo(b, "lifted_at").is_none());
    let open: Vec<&Value> = appeals.iter().filter(|a| jv(a, "status") == "open").collect();
    let done: Vec<&Value> = appeals.iter().filter(|a| jv(a, "status") != "open").take(20).collect();
    html! {
        section class="ac-card vip" {
            h2 { "Contestations en attente (" (open.len()) ")" }
            @if open.is_empty() { p class="muted" { "Aucune contestation à examiner." } } @else {
                div class="ac-list" { @for a in &open {
                    @let uid = jv(a, "user_id");
                    @let ban = match jo(a, "ban_id") { Some(id) => ban_by_id.get(&id).copied(), None => active_ban(&uid) };
                    article class="ac-item hot" {
                        div class="ac-meta" { (user_link(nm(&names, &uid), "")) span { (fmt_date_time_sec(Some(&jv(a, "created_at")))) } }
                        p class="ac-quote" { (jv(a, "message")) }
                        (ban_details(ban, &names, None))
                        div class="ac-actions" {
                            form action="/actions/handle-appeal" method="post" { (hid("id", &jv(a, "id"))) (hid("decision", "accept")) button type="submit" class="btn btn-primary" { "Accepter et débannir" } }
                            form action="/actions/handle-appeal" method="post" { (hid("id", &jv(a, "id"))) (hid("decision", "reject")) button type="submit" class="btn ac-btn-danger" { "Refuser" } }
                            a class="btn" href=(format!("/admin?tab=members&user={uid}")) { "Gérer le compte" }
                        }
                    }
                } }
            }
        }
        section class="ac-card" {
            h2 { "Comptes bannis (" (banned.len()) ")" }
            @if banned.is_empty() { p class="muted" { "Aucun compte banni." } } @else {
                div class="ac-list" { @for p in &banned {
                    article class="ac-item" {
                        div class="ac-meta" { (user_link(p.username.as_deref(), "")) span { (p.email.clone().unwrap_or_default()) } (pill("err", html! { (if p.ban_permanent { "Définitif".to_string() } else { format!("Jusqu’au {}", fmt_date_time(p.banned_until.as_deref())) }) })) }
                        (ban_details(active_ban(&p.id), &names, p.ban_reason.as_deref()))
                        div class="ac-actions" {
                            a class="btn" href=(format!("/admin?tab=members&user={}", p.id)) { "Gérer le compte" }
                            form action="/actions/unban-user" method="post" { (hid("user_id", &p.id)) (hid("return_to", "/admin?tab=bans")) button type="submit" class="btn btn-primary" { "Débannir" } }
                        }
                    }
                } }
            }
        }
        @if !done.is_empty() {
            section class="ac-card" {
                h2 { "Contestations traitées" }
                div class="ac-list" { @for a in &done {
                    @let acc = jv(a, "status") == "accepted";
                    article class="ac-item" {
                        div class="ac-meta" {
                            (pill(if acc { "ok" } else { "err" }, html! { (if acc { "Acceptée" } else { "Refusée" }) }))
                            (user_link(nm(&names, &jv(a, "user_id")), ""))
                            span { (fmt_date_time_sec(Some(&jv(a, "created_at")))) }
                            @if let Some(h) = jo(a, "handled_by") { span { "traitée par " (user_link(nm(&names, &h), "")) " le " (fmt_date_time_sec(Some(&jv(a, "handled_at")))) } }
                        }
                        p class="ac-quote" { (jv(a, "message")) }
                    }
                } }
            }
        }
    }
}

fn lock_item(key: &str, name: &str, help: &str, on: bool) -> Markup {
    html! {
        label class=(format!("ac-item ac-lock{}", if on { " on" } else { "" })) {
            span class="ac-lock-top" { input type="checkbox" name=(key) checked[on]; b { (name) } (pill(if on { "err" } else { "ok" }, html! { (if on { "Bloqué" } else { "Actif" }) })) }
            span class="muted small" { (help) }
        }
    }
}

/// Menus déroulants imbriqués : catégorie, sous-catégorie… dans l'ordre du catalogue.
fn feature_tree(list: &[&crate::locks::FeatureCat], depth: usize, on_of: &dyn Fn(&str) -> bool) -> Markup {
    let mut names: Vec<&str> = vec![];
    for c in list.iter().filter(|c| c.chemin.len() > depth) {
        if !names.contains(&c.chemin[depth].as_str()) { names.push(&c.chemin[depth]); }
    }
    html! {
        @for name in names {
            @let inside: Vec<&crate::locks::FeatureCat> = list.iter().copied().filter(|c| c.chemin.get(depth).is_some_and(|x| x == name)).collect();
            @let total: usize = inside.iter().map(|c| c.features.len()).sum();
            @let n = inside.iter().flat_map(|c| c.features.iter()).filter(|f| on_of(&crate::locks::feature_key(&f.id))).count();
            details data-anim-details class=(format!("lock-app lock-node lock-cat{}", if n > 0 { " has-on" } else { "" })) {
                summary {
                    b { (name) }
                    span class="muted small" { (total) " fonctionnalité" (if total > 1 { "s" } else { "" }) }
                    span class="grow" {}
                    span class="muted small lock-cat-n" { @if n > 0 { (n) " bloquée" (if n > 1 { "s" } else { "" }) } }
                }
                div class="feat-tools" {
                    button type="button" class="chip" data-cat-all="on" { "Tout bloquer" }
                    button type="button" class="chip" data-cat-all="off" { "Tout débloquer" }
                }
                (feature_tree(&inside, depth + 1, on_of))
                @for c in inside.iter().filter(|c| c.chemin.len() == depth + 1) {
                    div class="feat-grid" { @for f in &c.features {
                        @let key = crate::locks::feature_key(&f.id);
                        @if let Some(why) = &f.fixe {
                            label class="feat-row fixed" title=(why) { input type="checkbox" disabled; span { (f.nom) small { "Toujours active. " (why) } } }
                        } @else {
                            label class="feat-row" { input type="checkbox" name=(key) checked[on_of(&key)]; span { (f.nom) } }
                        }
                    } }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Restrictions
pub async fn settings_tab(ctx: &Ctx) -> Markup {
    // deux lectures : à elles seules, les fonctionnalités peuvent approcher la limite de 1000 lignes
    let (res, feats) = tokio::join!(
        rest(ctx, "/site_settings?select=key,enabled&enabled=eq.true&key=not.like.*:feat_x-*&limit=1000", Opts::default()),
        rest(ctx, crate::locks::FEATURE_LOCKS_QUERY, Opts::default()));
    let mut state: HashMap<String, bool> = res.rows::<Value>().iter().map(|r| (jv(r, "key"), jb(r, "enabled"))).collect();
    state.extend(feats.rows::<Value>().iter().map(|r| (jv(r, "key"), true)));
    // en cas d'échec, pas de formulaire : l'enregistrer débloquerait tout
    if !res.ok || !feats.ok { return html! { section class="ac-card" { h2 { "Restrictions du site" } p { "Lecture impossible pour le moment. Recharge la page avant de modifier les restrictions." } } }; }
    let on_of = |k: &str| state.get(k).copied().unwrap_or(false);
    let apps = crate::data::get_all_logiciels();
    let live = crate::app_data::get_all_apps_live(ctx).await;
    let active_global = LOCK_DEFS.iter().filter(|d| on_of(d.0)).count();
    let active_apps: usize = apps.iter().map(|a| APP_LOCK_DEFS.iter().filter(|d| on_of(&app_lock_key(&a.slug, d.0))).count()).sum();
    let catalog = &*crate::locks::DRAFT_CATALOG;
    let is_on = |f: &crate::locks::Feature| on_of(&crate::locks::feature_key(&f.id));
    let total_feats = catalog.categories.iter().flat_map(|c| c.features.iter()).count();
    let active_feats = catalog.categories.iter().flat_map(|c| c.features.iter()).filter(|f| is_on(f)).count();
    let active = active_global + active_apps + active_feats;
    html! {
        section class="ac-card" {
            h2 { "Restrictions du site (" (active) " active" (if active > 1 { "s" } else { "" }) ")" }
            p class="muted small" { "Coche une catégorie pour bloquer la fonction : les boutons correspondants sont grisés pour tout le monde. Décoche pour la réactiver à tout moment. La connexion d’un compte administrateur n’est jamais bloquée." }
            form action="/actions/save-locks" method="post" class="ac-form" data-locks="" {
                h3 class="lock-h" { "Toute la suite (" (active_global) " active" (if active_global > 1 { "s" } else { "" }) ")" }
                p class="muted small" { "Ces restrictions s’appliquent à " b { "toutes les applications" } " à la fois." }
                div class="ac-list" { @for d in LOCK_DEFS.iter() {
                    @let on = on_of(d.0);
                    label class=(format!("ac-item ac-lock{}", if on { " on" } else { "" })) {
                        span class="ac-lock-top" { input type="checkbox" name=(d.0) checked[on]; b { (d.1) } (pill(if on { "err" } else { "ok" }, html! { (if on { "Bloqué" } else { "Actif" }) })) }
                        span class="muted small" { (d.2) }
                    }
                } }
                h3 class="lock-h" { "Restrictions propres à chaque application (" (active_apps + active_feats) " active" (if active_apps + active_feats > 1 { "s" } else { "" }) ")" }
                p class="muted small" { "Déplie une application : ce qui concerne le site, puis les fonctionnalités du logiciel, avec leur propre recherche." }
                div class="lock-apps" {
                    @for a in &apps {
                        @let draft = a.slug == crate::locks::FEATURE_APP;
                        @let n = APP_LOCK_DEFS.iter().filter(|d| on_of(&app_lock_key(&a.slug, d.0))).count() + if draft { active_feats } else { 0 };
                        details data-anim-details class=(format!("lock-app{}", if n > 0 { " has-on" } else { "" })) style=(crate::pages::public::theme_style(a)) {
                            summary {
                                (app_icon(a, "lock-ico", None))
                                b { (a.nom) }
                                @if live.iter().any(|l| l.slug == a.slug && l.released()) { (pill("ok", html! { "Disponible" })) } @else if live.iter().any(|l| l.slug == a.slug && l.is_beta()) { (pill("violet", html! { "Bêta" })) } @else { (pill("muted", html! { "En développement" })) }
                                span class="grow" {}
                                @if n > 0 { (pill("err", html! { (n) " bloquée" (if n > 1 { "s" } else { "" }) })) } @else { span class="muted small" { "Aucune restriction" } }
                            }
                            details data-anim-details class="lock-app lock-node" {
                                summary { b { "Sur le site" } span class="grow" {} span class="muted small" { "Bugs, idées, téléchargements" } }
                                div class="ac-list" { @for d in APP_LOCK_DEFS.iter().filter(|d| !d.0.starts_with("feat_")) { (lock_item(&app_lock_key(&a.slug, d.0), d.1, d.2, on_of(&app_lock_key(&a.slug, d.0)))) } }
                            }
                            details data-anim-details class="lock-app lock-node" data-app-feats="" {
                                summary { b { "Fonctionnalités du logiciel" } span class="grow" {} @if draft { span class="muted small" { (total_feats) " fonctionnalités" } } }
                                div class="lock-tools" {
                                    input class="ac-input" type="search" data-lock-search="" placeholder=(format!("Rechercher dans {}…", a.nom)) aria-label=(format!("Rechercher une fonctionnalité de {}", a.nom)) autocomplete="off";
                                    label class="ac-check" { input type="checkbox" data-lock-only=""; " Bloquées seulement" }
                                    span class="muted small" data-lock-count="" role="status" {}
                                    button type="button" class="btn" data-lock-bulk="on" hidden { "Bloquer les résultats" }
                                    button type="button" class="btn" data-lock-bulk="off" hidden { "Débloquer les résultats" }
                                }
                                div class="ac-list" { @for d in APP_LOCK_DEFS.iter().filter(|d| d.0.starts_with("feat_")) { (lock_item(&app_lock_key(&a.slug, d.0), d.1, d.2, on_of(&app_lock_key(&a.slug, d.0)))) } }
                                @if draft {
                                    p class="muted small lock-note" { "Une par une, pour Skript Draft " (catalog.version) " et les versions suivantes. Les fonctions « toujours actives » protègent les cours." }
                                    div class="lock-apps lock-tree" { (feature_tree(&catalog.categories.iter().collect::<Vec<_>>(), 0, &on_of)) }
                                }
                            }
                        }
                    }
                }
                div class="lock-save" { button type="submit" class="btn btn-primary" { "Enregistrer les restrictions" } }
            }
        }
    }
}

// ---------------------------------------------------------------- Annonces
fn announce_scope_opts() -> Vec<(String, String)> {
    let mut o = vec![("all".to_string(), "Site et applications".to_string()), ("site".to_string(), "Site internet uniquement".to_string())];
    o.extend(crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.nom.clone())));
    o
}

pub async fn announcements_tab(ctx: &Ctx) -> Markup {
    let res = rest(ctx, "/announcements?select=*&order=created_at.desc&limit=100", Opts::default()).await;
    let items = res.rows::<Value>();
    let now = now_ms();
    let levels = opts(&ANNOUNCE_LEVELS);
    let audiences = opts(&ANNOUNCE_AUDIENCES);
    let scopes = announce_scope_opts();
    let units = opts(&BAN_UNITS.iter().copied().filter(|u| u.0 != "years").collect::<Vec<_>>());
    html! {
        section class="ac-card" {
            h2 { "Publier une annonce" }
            p class="muted small" { "L’annonce s’affiche tout en haut du site et/ou dans les applications, selon « Où afficher », pendant la durée choisie ou jusqu’à une date précise : verte (faible), jaune (modérée), rouge (grave, non masquable) ou violette (annonce spéciale). Tu peux la réserver à un rôle précis : Administrateurs, Modérateurs, Bêta-testeurs, ou Tout le monde." }
            form action="/actions/create-announcement" method="post" class="ac-form" {
                div class="ac-row-split" {
                    label class="ac-field" { span { "Titre (facultatif)" } input class="ac-input" name="title" maxlength="120" placeholder="Maintenance prévue"; }
                    div class="ac-field" { span { "Importance" } (select("level", &levels, "low", "Choisir…", false, "")) }
                }
                div class="ac-row-split" {
                    div class="ac-field" { span { "Visible par" } (select("audience", &audiences, "all", "Choisir…", false, "")) }
                    div class="ac-field" { span { "Où afficher" } (select("scope", &scopes, "all", "Choisir…", false, "")) }
                }
                label class="ac-field" { span { "Message" } textarea class="ac-input" name="message" minlength="3" maxlength="600" required style="min-height:80px" {} }
                div class="ac-row-split" {
                    label class="ac-field" { span { "Durée d’affichage" } input class="ac-input" type="number" name="amount" min="1" max="1000" value="1"; }
                    div class="ac-field" { span { "Unité" } (select("unit", &units, "days", "Choisir…", false, "")) }
                }
                label class="ac-field" { span { "Ou disparaître à une date précise (facultatif, heure de Paris)" } input class="ac-input" type="datetime-local" name="ends_at"; }
                p class="muted small" { "Une date future remplace la durée ci-dessus." }
                div { button type="submit" class="btn btn-primary" { "Publier l’annonce" } }
            }
        }
        section class="ac-card" {
            h2 { "Annonces (" (items.len()) ")" }
            @if items.is_empty() { p class="muted" { "Aucune annonce." } } @else {
                div class="ac-list" { @for a in &items {
                    @let lvl = jv(a, "level");
                    @let aud = { let v = jv(a, "audience"); if v.is_empty() { "all".to_string() } else { v } };
                    @let scope = { let v = jv(a, "scope"); if v.is_empty() { "all".to_string() } else { v } };
                    @let active = ms(&jv(a, "starts_at")) <= now && ms(&jv(a, "ends_at")) > now;
                    article class="ac-item" {
                        div class="ac-meta" {
                            (pill(match lvl.as_str() { "low" => "ok", "medium" => "warn", "special" => "violet", _ => "err" }, html! { (match lvl.as_str() { "low" => "Faible", "medium" => "Modérée", "special" => "Spéciale", _ => "Grave" }) }))
                            (pill("info", html! { (ANNOUNCE_AUDIENCES.iter().find(|x| x.0 == aud.as_str()).map(|x| x.1).unwrap_or("Tout le monde")) }))
                            (pill("violet", html! { (scopes.iter().find(|x| x.0 == scope).map(|x| x.1.as_str()).unwrap_or(scope.as_str())) }))
                            (pill(if active { "ok" } else { "neutral" }, html! { (if active { "Affichée" } else { "Terminée" }) }))
                            span { "jusqu’au " (fmt_date_time(Some(&jv(a, "ends_at")))) }
                        }
                        @if let Some(t) = jo(a, "title") { h4 { (t) } }
                        p style="margin:0;white-space:pre-wrap" { (jv(a, "message")) }
                        details class="ac-edit ac-anim" {
                            summary { "Modifier cette annonce" }
                            form action="/actions/update-announcement" method="post" class="ac-form" style="margin-top:.6rem" {
                                (hid("id", &jv(a, "id")))
                                div class="ac-row-split" {
                                    label class="ac-field" { span { "Titre" } input class="ac-input" name="title" value=(jv(a, "title")) maxlength="120"; }
                                    div class="ac-field" { span { "Importance" } (select("level", &levels, &lvl, "Choisir…", false, "")) }
                                    div class="ac-field" { span { "Visible par" } (select("audience", &audiences, &aud, "Choisir…", false, "")) }
                                    div class="ac-field" { span { "Où afficher" } (select("scope", &scopes, &scope, "Choisir…", false, "")) }
                                    label class="ac-field" { span { "Fin de l’affichage" } input class="ac-input" type="datetime-local" name="ends_at" value=(to_input_date_time(&jv(a, "ends_at"))) required; }
                                }
                                label class="ac-field" { span { "Message" } textarea class="ac-input" name="message" minlength="3" maxlength="600" required style="min-height:80px" { (jv(a, "message")) } }
                                div { button type="submit" class="btn btn-primary" { "Enregistrer les modifications" } }
                            }
                        }
                        form action="/actions/delete-announcement" method="post" { (hid("id", &jv(a, "id"))) button type="submit" class="btn ac-btn-danger" { "Supprimer" } }
                    }
                } }
            }
        }
    }
}

// ---------------------------------------------------------------- Avertissements
const WARN_LEVEL_OPTS: [(&str, &str); 3] = [("medium", "Jaune (modéré)"), ("high", "Rouge (grave)"), ("special", "Violet (spécial)")];

fn warn_scope_opts() -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = vec![("site".to_string(), "Site internet (page d’accueil)".to_string())];
    o.extend(crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.nom.clone())));
    o
}

pub async fn warnings_tab(ctx: &Ctx) -> Markup {
    let res = rest(ctx, "/site_warnings?select=*&order=created_at.desc&limit=100", Opts::default()).await;
    let items = res.rows::<Value>();
    let now = now_ms();
    let levels = opts(&WARN_LEVEL_OPTS);
    let scopes = warn_scope_opts();
    let mut units = BAN_UNITS.iter().copied().filter(|u| u.0 != "years").collect::<Vec<_>>();
    units.push(("forever", "Sans limite de durée"));
    let units = opts(&units);
    html! {
        section class="ac-card" {
            h2 { "Publier un avertissement" }
            p class="muted small" { "L’avertissement s’affiche dans un encadré coloré : sur la page de présentation et la page « Dernière version » de l’application choisie, ou sur la page d’accueil s’il concerne le site entier. Exemples : application non signée, mise à jour reportée…" }
            form action="/actions/create-warning" method="post" class="ac-form" {
                div class="ac-row-split" {
                    div class="ac-field" { span { "Concerne" } (select("scope", &scopes, "site", "Choisir…", false, "")) }
                    div class="ac-field" { span { "Couleur" } (select("level", &levels, "medium", "Choisir…", false, "")) }
                }
                label class="ac-field" { span { "Titre" } input class="ac-input" name="title" minlength="2" maxlength="120" required placeholder="Application non signée"; }
                label class="ac-field" { span { "Description" } textarea class="ac-input" name="description" maxlength="1000" style="min-height:80px" {} }
                div class="ac-row-split" {
                    label class="ac-field" { span { "Durée d’affichage" } input class="ac-input" type="number" name="amount" min="1" max="1000" value="1"; }
                    div class="ac-field" { span { "Unité" } (select("unit", &units, "days", "Choisir…", false, "")) }
                }
                div { button type="submit" class="btn btn-primary" { "Publier l’avertissement" } }
            }
        }
        section class="ac-card" {
            h2 { "Avertissements (" (items.len()) ")" }
            @if items.is_empty() { p class="muted" { "Aucun avertissement." } } @else {
                div class="ac-list" { @for w in &items {
                    @let lvl = jv(w, "level");
                    @let scope = { let v = jv(w, "scope"); if v.is_empty() { "site".to_string() } else { v } };
                    @let active = ms(&jv(w, "starts_at")) <= now && ms(&jv(w, "ends_at")) > now;
                    article class="ac-item" {
                        div class="ac-meta" {
                            (pill(match lvl.as_str() { "medium" => "warn", "special" => "violet", _ => "err" }, html! { (match lvl.as_str() { "medium" => "Modéré", "special" => "Spécial", _ => "Grave" }) }))
                            (pill("info", html! { (if scope == "site" { "Site internet".to_string() } else { app_name(&scope) }) }))
                            (pill(if active { "ok" } else { "neutral" }, html! { (if active { "Affiché" } else { "Terminé" }) }))
                            span { "jusqu’au " (fmt_date_time(Some(&jv(w, "ends_at")))) }
                        }
                        h4 { (jv(w, "title")) }
                        @if let Some(d) = jo(w, "description") { p style="margin:0;white-space:pre-wrap" { (d) } }
                        details class="ac-edit" {
                            summary { "Modifier cet avertissement" }
                            form action="/actions/update-warning" method="post" class="ac-form" style="margin-top:.6rem" {
                                (hid("id", &jv(w, "id")))
                                div class="ac-row-split" {
                                    div class="ac-field" { span { "Concerne" } (select("scope", &scopes, &scope, "Choisir…", false, "")) }
                                    div class="ac-field" { span { "Couleur" } (select("level", &levels, &lvl, "Choisir…", false, "")) }
                                    label class="ac-field" { span { "Fin de l’affichage" } input class="ac-input" type="datetime-local" name="ends_at" value=(to_input_date_time(&jv(w, "ends_at"))) required; }
                                }
                                label class="ac-field" { span { "Titre" } input class="ac-input" name="title" value=(jv(w, "title")) minlength="2" maxlength="120" required; }
                                label class="ac-field" { span { "Description" } textarea class="ac-input" name="description" maxlength="1000" style="min-height:80px" { (jv(w, "description")) } }
                                div { button type="submit" class="btn btn-primary" { "Enregistrer les modifications" } }
                            }
                        }
                        form action="/actions/delete-warning" method="post" { (hid("id", &jv(w, "id"))) button type="submit" class="btn ac-btn-danger" { "Supprimer" } }
                    }
                } }
            }
        }
    }
}

// ---------------------------------------------------------------- Actualités
pub async fn news_tab(ctx: &Ctx) -> Markup {
    let res = rest(ctx, "/news?order=published_at.desc&limit=100", Opts::default()).await;
    let items = res.rows::<Value>();
    let names = fetch_usernames(ctx, &ids(&items, "author_id")).await;
    html! {
        section class="ac-card" {
            h2 { "Publier une actualité" }
            form action="/actions/create-news" method="post" class="ac-form" {
                div class="ac-row-split" {
                    label class="ac-field" { span { "Titre" } input class="ac-input" name="title" maxlength="160" required; }
                    label class="ac-field" { span { "Slug (vide = généré depuis le titre)" } input class="ac-input" name="slug" maxlength="100" placeholder="ma-super-actu"; }
                }
                div class="ac-field" { span { "Concerne" } (select("app", &scope_opts(), "general", "Choisir…", false, "")) }
                label class="ac-field" { span { "Résumé" } input class="ac-input" name="summary" maxlength="400"; }
                label class="ac-field" { span { "Contenu" } textarea class="ac-input" name="content" maxlength="20000" {} }
                div { button type="submit" class="btn btn-primary" { "Publier" } }
            }
        }
        section class="ac-card" {
            h2 { "Actualités (" (items.len()) ")" }
            @if items.is_empty() { p class="muted" { "Aucune actualité." } } @else {
                div class="ac-list" { @for n in &items {
                    @let published = jb(n, "is_published");
                    article class="ac-item" {
                        div class="ac-meta" {
                            b { (jv(n, "title")) } (pill("neutral", html! { (scope_label(&jo(n, "app").unwrap_or_default())) })) span { "/" (jv(n, "slug")) } span { (fmt_date(Some(&jv(n, "published_at")))) }
                            @if !published { (pill("warn", html! { "Brouillon" })) }
                            @if let Some(a) = jo(n, "author_id") { span { "par " (user_link(nm(&names, &a), "")) } }
                        }
                        @if let Some(s) = jo(n, "summary") { p class="muted" { (s) } }
                        details class="ac-edit" data-anim-details {
                            summary { "Modifier cette actualité" }
                            form action="/actions/update-news" method="post" class="ac-form" style="margin-top:.6rem" {
                                (hid("id", &jv(n, "id")))
                                div class="ac-field" { span { "Concerne" } (select("app", &scope_opts(), &jo(n, "app").unwrap_or_else(|| "general".to_string()), "Choisir…", false, "")) }
                                div class="ac-row-split" {
                                    label class="ac-field" { span { "Titre" } input class="ac-input" name="title" value=(jv(n, "title")) maxlength="160" required; }
                                    label class="ac-field" { span { "Slug" } input class="ac-input" name="slug" value=(jv(n, "slug")) maxlength="100"; }
                                }
                                label class="ac-field" { span { "Résumé" } input class="ac-input" name="summary" value=(jv(n, "summary")) maxlength="400"; }
                                label class="ac-field" { span { "Contenu" } textarea class="ac-input" name="content" maxlength="20000" { (jv(n, "content")) } }
                                label class="ac-check" { input type="checkbox" name="is_published" checked[published]; " Publiée (décoche pour la masquer sans la supprimer)" }
                                div { button type="submit" class="btn btn-primary" { "Enregistrer les modifications" } }
                            }
                        }
                        form action="/actions/delete-news" method="post" { (hid("id", &jv(n, "id"))) button type="submit" class="btn ac-btn-danger" { "Supprimer" } }
                    }
                } }
            }
        }
    }
}

// ---------------------------------------------------------------- Bugs
pub async fn bugs_tab(ctx: &Ctx, app_f: &str) -> Markup {
    let filt = if app_f.is_empty() { String::new() } else { format!("&app=eq.{app_f}") };
    let res = rest(ctx, &format!("/bug_reports?select=*{filt}&order=created_at.desc&limit=300"), Opts::default()).await;
    let mut bugs = res.rows::<Value>();
    let active = |b: &Value| if matches!(jv(b, "status").as_str(), "open" | "in_progress") { 0 } else { 1 };
    let rank = |b: &Value| match jv(b, "severity").as_str() { "critical" => 0, "normal" => 1, _ => 2 };
    bugs.sort_by(|a, b| active(a).cmp(&active(b)).then(rank(a).cmp(&rank(b))).then(ms(&jv(b, "created_at")).cmp(&ms(&jv(a, "created_at")))));
    let names = fetch_usernames(ctx, &ids(&bugs, "user_id")).await;
    let status_opts = opts(&[("open", "Ouvert"), ("in_progress", "En cours"), ("resolved", "Résolu"), ("closed", "Fermé")]);
    html! {
        (admin_chips("bugs", app_f, false))
        section class="ac-card" {
            h2 { "Rapports de bugs (" (bugs.len()) ")" }
            p class="muted small" { "Triés : bugs actifs d’abord, puis par sévérité, puis par date." }
            @if bugs.is_empty() { p class="muted" { "Aucun bug signalé." } } @else {
                div class="ac-list" { @for b in &bugs {
                    @let st = jv(b, "status"); @let sev = jv(b, "severity");
                    @let pc: Option<crate::sb::PcConfig> = b.get("pc_config").and_then(|p| serde_json::from_value(p.clone()).ok());
                    @let rows = describe_pc(pc.as_ref());
                    article class=(format!("ac-item{}", if sev == "critical" && active(b) == 0 { " hot" } else { "" })) {
                        div class="ac-meta" {
                            (pill("neutral", html! { (app_name(&jo(b, "app").unwrap_or_else(|| crate::data::DB_APP_SLUG.to_string()))) }))
                            (pill(bug_tone(&st), html! { (bug_status_label(&st)) }))
                            (pill(severity_tone(&sev), html! { (severity_label(&sev)) }))
                            @if jv(b, "channel") == "beta" { (pill("violet", html! { "Bêta" })) }
                            @if let Some(u) = jo(b, "user_id") { (user_link(nm(&names, &u), "")) } @else { b { "Anonyme" (match jo(b, "contact") { Some(c) => format!(" ({c})"), None => String::new() }) } }
                            @if let Some(v) = jo(b, "app_version") { span { "v" (v) } }
                            span { (fmt_date_time_sec(Some(&jv(b, "created_at")))) }
                        }
                        h4 { (jv(b, "title")) }
                        p class="ac-quote" { (jv(b, "description")) }
                        @if let Some(sp) = jo(b, "screenshot_path") {
                            @let url = format!("{}/storage/v1/object/public/bug-screenshots/{}", *SUPABASE_URL, sp);
                            a href=(url) target="_blank" rel="noopener noreferrer" class="ac-shot-link" { img src=(url) alt="Capture d’écran jointe" class="ac-shot-preview" loading="lazy"; }
                        }
                        ul class="ac-kv" {
                            li { b { "Windows" } span { (jo(b, "windows_version").unwrap_or_else(|| "non renseigné".into())) } }
                            @for (l, v) in &rows { li { b { (l) } span { (v) } } }
                        }
                        form action="/actions/update-bug" method="post" class="ac-form" {
                            (hid("id", &jv(b, "id")))
                            div class="ac-field" style="max-width:260px" { span { "Statut" } (select("status", &status_opts, &st, "Choisir…", false, "")) }
                            label class="ac-field" { span { "Note visible par le membre" } textarea class="ac-input" name="admin_note" maxlength="2000" style="min-height:70px" { (jv(b, "admin_note")) } }
                            div { button type="submit" class="btn btn-primary" { "Enregistrer" } }
                        }
                        details class="ac-revoke" data-anim-details {
                            summary { "Supprimer ce bug" }
                            p class="muted small" { "Suppression définitive." }
                            form action="/actions/delete-bug" method="post" { (hid("id", &jv(b, "id"))) button type="submit" class="btn ac-btn-danger" { "Confirmer la suppression" } }
                        }
                    }
                } }
            }
        }
    }
}

// ---------------------------------------------------------------- Idées
pub async fn ideas_tab(ctx: &Ctx, app_f: &str) -> Markup {
    let filt = if app_f.is_empty() { String::new() } else { format!("&app=eq.{app_f}") };
    let res = rest(ctx, &format!("/feature_requests?order=pinned_at.desc.nullslast,votes_count.desc,created_at.desc&limit=300{filt}"), Opts::default()).await;
    let ideas = res.rows::<Value>();
    let names = fetch_usernames(ctx, &ids(&ideas, "user_id")).await;
    let notes_res = rest(ctx, "/idea_notes?select=feature_id,note", Opts::default()).await;
    let notes: HashMap<String, String> = notes_res.rows::<Value>().iter().map(|n| (jv(n, "feature_id"), jv(n, "note"))).collect();
    let status_opts = opts(&[("under_review", "À l’étude"), ("planned", "Planifié"), ("in_progress", "En cours"), ("completed", "Terminé"), ("declined", "Refusé")]);
    html! {
        (admin_chips("ideas", app_f, true))
        @for (label, closed) in [("Idées ouvertes", false), ("Idées fermées", true)] {
        @let group: Vec<&Value> = ideas.iter().filter(|i| idea_closed(&jv(i, "status")) == closed).collect();
        section class="ac-card" {
            h2 { (label) " (" (group.len()) ")" }
            p class="muted small" { (if closed { "Statut Terminé ou Refusé : ni vote ni épinglage." } else { "Statut À l’étude, Planifié ou En cours." }) }
            @if group.is_empty() { p class="muted" { "Aucune idée." } } @else {
                div class="ac-list" { @for f in &group {
                    @let pinned = !closed && jo(f, "pinned_at").is_some(); @let st = jv(f, "status"); @let id = jv(f, "id");
                    article class="ac-item" {
                        div class="ac-meta" {
                            (pill("neutral", html! { (app_name(&jo(f, "app").unwrap_or_else(|| crate::data::DB_APP_SLUG.to_string()))) }))
                            @if pinned { (pill("violet", html! { "📌 Épinglée" })) }
                            (pill(feature_tone(&st), html! { (feature_status_label(&st)) }))
                            b { "▲ " (jn(f, "votes_up")) " · ▼ " (jn(f, "votes_down")) }
                            (user_link(nm(&names, &jv(f, "user_id")), ""))
                            span { (fmt_date(Some(&jv(f, "created_at")))) }
                        }
                        h4 { (jv(f, "title")) }
                        @if let Some(d) = jo(f, "description") { p class="muted" style="white-space:pre-wrap" { (d) } }
                        form action="/actions/update-feature-status" method="post" class="ac-actions" {
                            (hid("id", &id))
                            div style="min-width:200px" { (select("status", &status_opts, &st, "Choisir…", false, "")) }
                            button type="submit" class="btn" { "Mettre à jour" }
                        }
                        @if !closed { form action="/actions/toggle-pin-idea" method="post" { (hid("id", &id)) (hid("pin", if pinned { "0" } else { "1" })) button type="submit" class="btn" { (if pinned { "📌 Désépingler" } else { "📌 Épingler en haut du fil" }) } } }
                        form action="/actions/save-idea-note" method="post" class="ac-form" {
                            (hid("feature_id", &id))
                            label class="ac-field" { span { "📝 Note pour l’auteur de l’idée (visible par lui seul, vide = supprimer)" } textarea class="ac-input" name="note" maxlength="1000" style="min-height:70px" { (notes.get(&id).cloned().unwrap_or_default()) } }
                            div { button type="submit" class="btn" { "Enregistrer la note" } }
                        }
                        form action="/actions/delete-feature-request" method="post" { (hid("id", &id)) button type="submit" class="btn ac-btn-danger" { "Supprimer du fil" } }
                    }
                } }
            }
        }
        }
    }
}

// ---------------------------------------------------------------- Signalements
pub async fn reports_tab(ctx: &Ctx, is_admin: bool) -> Markup {
    let res = rest(ctx, "/reports?select=*&order=created_at.desc&limit=300", Opts::default()).await;
    let all = res.rows::<Value>();
    let mut uids: Vec<Option<String>> = vec![];
    for r in &all { uids.push(jo(r, "reporter_id")); uids.push(jo(r, "target_user_id")); }
    let names = fetch_usernames(ctx, &uids).await;
    let comment_ids: Vec<String> = all.iter().filter(|r| jv(r, "target_type") == "help_comment").map(|r| jv(r, "target_id")).collect();
    let cmts = if comment_ids.is_empty() { None } else { Some(rest(ctx, &format!("/help_comments?select=id,post_id&id=in.({})", comment_ids.join(",")), Opts::default()).await) };
    let post_of: HashMap<String, String> = cmts.map(|c| c.rows::<Value>().iter().map(|x| (jv(x, "id"), jv(x, "post_id"))).collect()).unwrap_or_default();
    let link_of = |r: &Value| -> Option<String> {
        let (t, tid) = (jv(r, "target_type"), jv(r, "target_id"));
        match t.as_str() {
            "idea" => Some(format!("/roadmap#idee-{tid}")),
            "help_post" => Some(format!("/help/{tid}")),
            "help_comment" => post_of.get(&tid).filter(|p| !p.is_empty()).map(|p| format!("/help/{p}#c-{tid}")),
            _ => jo(r, "target_user_id").and_then(|u| names.get(&u).cloned()).map(|n| format!("/u/{}", enc(&n))),
        }
    };
    let groups: [(&str, &[&str]); 3] = [("Profils, pseudos et bios", &["profile", "username", "bio"]), ("Idées", &["idea"]), ("Forum d’aide", &["help_post", "help_comment"])];
    html! {
        @for (label, types) in groups {
            @let list: Vec<&Value> = all.iter().filter(|r| types.contains(&jv(r, "target_type").as_str())).collect();
            @let open_n = list.iter().filter(|r| jv(r, "status") == "open").count();
            section class="ac-card" {
                h2 { (label) " (" (open_n) " ouvert" (if open_n > 1 { "s" } else { "" }) " · " (list.len()) " au total)" }
                @if list.is_empty() { p class="muted" { "Aucun signalement." } } @else {
                    div class="ac-list" { @for r in &list {
                        @let st = jv(r, "status"); @let tt = jv(r, "target_type"); @let id = jv(r, "id");
                        @let reason = jv(r, "reason");
                        article class=(format!("ac-item{}", if st == "open" { " hot" } else { "" })) {
                            div class="ac-meta" {
                                (pill(if st == "open" { "err" } else if st == "actioned" { "ok" } else { "neutral" }, html! { (if st == "open" { "Ouvert" } else if st == "actioned" { "Traité" } else { "Classé" }) }))
                                (pill("neutral", html! { (report_target_label(&tt)) }))
                                b { (REPORT_REASONS.iter().find(|x| x.0 == reason).map(|x| x.1.to_string()).unwrap_or(reason.clone())) }
                                span { "par " (user_link(jo(r, "reporter_id").and_then(|u| names.get(&u).map(|s| s.as_str())), "")) }
                                @if let Some(t) = jo(r, "target_user_id") { span { "contre " (user_link(nm(&names, &t), "")) } }
                                span { (fmt_date_time_sec(Some(&jv(r, "created_at")))) }
                            }
                            @if let Some(d) = jo(r, "details") { p style="margin:0;white-space:pre-wrap" { b { "Description :" } " " (d) } }
                            @if let Some(s) = jo(r, "snapshot") { p class="ac-quote" { (s) } }
                            div class="ac-actions" {
                                @if let Some(l) = link_of(r) { a class="btn" href=(l) { "Voir le contenu" } }
                                @if is_admin { @if let Some(t) = jo(r, "target_user_id") { a class="btn" href=(format!("/admin?tab=members&user={t}")) { "Gérer le compte" } } }
                                @if matches!(tt.as_str(), "idea" | "help_post" | "help_comment") { form action="/actions/delete-reported-content" method="post" { (hid("id", &id)) button type="submit" class="btn ac-btn-danger" { "Supprimer le contenu" } } }
                                @if st == "open" {
                                    form action="/actions/update-report" method="post" { (hid("id", &id)) (hid("status", "actioned")) button type="submit" class="btn btn-primary" { "Marquer traité" } }
                                    form action="/actions/update-report" method="post" { (hid("id", &id)) (hid("status", "dismissed")) button type="submit" class="btn" { "Classer sans suite" } }
                                } @else { form action="/actions/update-report" method="post" { (hid("id", &id)) (hid("status", "open")) button type="submit" class="btn" { "Rouvrir" } } }
                            }
                            @if let Some(t) = jo(r, "target_user_id") { details class="ac-revoke" { summary { "Sanctionner : bannir ce compte" } (ban_form(&t, !is_admin, "/admin?tab=reports")) } }
                        }
                    } }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Forum d'aide
pub async fn help_tab(ctx: &Ctx) -> Markup {
    let res = rest(ctx, "/help_posts?select=*&status=eq.open&order=created_at.asc&limit=200", Opts::default()).await;
    let posts = res.rows::<Value>();
    let names = fetch_usernames(ctx, &ids(&posts, "user_id")).await;
    html! {
        section class="ac-card" {
            h2 { "Sujets d’aide ouverts (" (posts.len()) ")" }
            p class="muted small" { "Ouvre un sujet pour y répondre, puis marque-le comme résolu ou supprime-le." }
            @if posts.is_empty() { p class="muted" { "Aucun sujet ouvert." } } @else {
                div class="ac-list" { @for p in &posts {
                    @let id = jv(p, "id");
                    article class="ac-item" {
                        div class="ac-meta" { (user_link(nm(&names, &jv(p, "user_id")), "")) span { (fmt_date_time(Some(&jv(p, "created_at")))) } }
                        h4 { a href=(format!("/help/{id}")) class="ac-user" { (jv(p, "title")) } }
                        div class="ac-actions" {
                            a class="btn btn-primary" href=(format!("/help/{id}")) { "Ouvrir et répondre" }
                            form action="/actions/set-help-status" method="post" { (hid("post_id", &id)) (hid("status", "resolved")) (hid("return_to", "/admin?tab=help")) button type="submit" class="btn" { "Marquer résolu" } }
                            details class="ac-revoke" { summary { "Supprimer" } form action="/actions/delete-help-post" method="post" { (hid("post_id", &id)) (hid("return_to", "/admin?tab=help")) button type="submit" class="btn ac-btn-danger" { "Confirmer la suppression" } } }
                        }
                    }
                } }
            }
        }
    }
}