//! /admin : coque, onglets Membres (+ ManagePanel) et Changelogs. Autres onglets : admin2.rs
use super::common::*;
use super::content::{jn, jo, jv};
use crate::act::{check_can_manage, is_banned, is_uuid};
use crate::badges::BADGES;
use crate::components::*;
use crate::ctx::Ctx;
use crate::format::{enc, fmt_date, fmt_date_time, release_type_label, role_label, to_input_date_time};
use crate::sb::{get_current_profile, rest, supabase_count, Opts, Profile};
use crate::ui::{flash, render, Page};
use crate::users::get_rarity;
use axum::response::Response;
use maud::{html, Markup};

pub const ALL_TABS: [(&str, &str, &str); 12] = [
    ("members", "Membres & candidatures", "admin"), ("bans", "Bannissements", "admin"), ("announcements", "Annonces", "admin"), ("warnings", "Avertissements", "admin"),
    ("settings", "Restrictions", "admin"), ("changelogs", "Versions et changelogs", "admin"), ("downloads", "Téléchargements", "admin"), ("news", "Actualités", "admin"),
    ("bugs", "Bugs", "staff"), ("ideas", "Boîte à idées", "staff"), ("reports", "Signalements", "staff"), ("help", "Forum d’aide", "staff"),
];

pub async fn admin(ctx: &Ctx, q: &Q) -> Response {
    let Some(me) = get_current_profile(ctx).await else { return crate::act::go("/login", "error", "Connecte-toi pour continuer.") };
    if me.role != "admin" && me.role != "moderator" { return crate::act::redirect("/dashboard"); }
    let is_admin = me.role == "admin";
    let tabs: Vec<_> = ALL_TABS.iter().filter(|t| t.2 == "staff" || is_admin).collect();
    let requested = first(q, "tab");
    let tab = tabs.iter().find(|t| t.0 == requested).unwrap_or(&tabs[0]).0;
    // filtre par application (Bugs, Boîte à idées, Versions et changelogs) : ?app=skript-matrix ; « suite » existe seulement pour les idées
    let app_raw = first(q, "app");
    let app_f = if crate::data::get_logiciel_by_slug(&app_raw).is_some() || (tab == "ideas" && app_raw == "suite") { app_raw } else { String::new() };
    let z = async { 0i64 };
    let (members, open_bugs, pending_beta, ideas, open_reports, open_help) = tokio::join!(
        async { if is_admin { supabase_count(ctx, "/profiles").await } else { z.await } },
        supabase_count(ctx, "/bug_reports?status=eq.open"),
        async { if is_admin { supabase_count(ctx, "/profiles?beta_status=eq.pending").await } else { 0 } },
        supabase_count(ctx, "/feature_requests?status=not.in.(completed,declined)"), supabase_count(ctx, "/reports?status=eq.open"), supabase_count(ctx, "/help_posts?status=eq.open"));
    let content = match tab {
        "members" => members_tab(ctx, &me, &first(q, "q"), &first(q, "role"), &first(q, "user")).await,
        "bans" => super::admin2::bans_tab(ctx).await,
        "announcements" => super::admin2::announcements_tab(ctx).await,
        "warnings" => super::admin2::warnings_tab(ctx).await,
        "settings" => super::admin2::settings_tab(ctx).await,
        "changelogs" => changelogs_tab(ctx, &app_f, &first(q, "cfg")).await,
        "downloads" => downloads_tab(ctx).await,
        "news" => super::admin2::news_tab(ctx).await,
        "bugs" => super::admin2::bugs_tab(ctx, &app_f).await,
        "ideas" => super::admin2::ideas_tab(ctx, &app_f).await,
        "reports" => super::admin2::reports_tab(ctx, is_admin).await,
        _ => super::admin2::help_tab(ctx).await,
    };
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" {
                div class="grow" { h1 { (if is_admin { "Administration" } else { "Modération" }) } p class="muted" { "Connecté en tant que " (me.username.clone().unwrap_or_default()) " (" (if is_admin { "administrateur" } else { "modérateur" }) ")" } }
                a class="btn" href="/dashboard" { "Mon profil" }
            }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            div class="ac-stats" {
                @if is_admin { div class="ac-stat" { b { (members) } span { "Inscrits" } } }
                div class="ac-stat" { b { (open_bugs) } span { "Bugs ouverts" } }
                @if is_admin { div class="ac-stat" { b { (pending_beta) } span { "Candidatures Bêta" } } }
                div class="ac-stat" { b { (ideas) } span { "Idées ouvertes" } }
                div class="ac-stat" { b { (open_reports) } span { "Signalements ouverts" } }
                div class="ac-stat" { b { (open_help) } span { "Sujets d’aide ouverts" } }
            }
            nav class="ac-tabs" aria-label="Sections d’administration" {
                @for (key, label, _) in &tabs { a href=(format!("/admin?tab={key}")) class=(format!("ac-tab{}", if tab == *key { " on" } else { "" })) aria-current=[if tab == *key { Some("page") } else { None }] { (label) } }
            }
            (content)
        }
    };
    render(ctx, Page::titled("Administration", body)).await
}

fn role_order(r: &str) -> i32 { match r { "admin" => 0, "moderator" => 1, "beta" => 2, _ => 3 } }

async fn members_tab(ctx: &Ctx, me: &Profile, q: &str, role_filter: &str, user_id: &str) -> Markup {
    let (pending_res, members_res, rarity) = tokio::join!(rest(ctx, "/profiles?beta_status=eq.pending&order=created_at.asc", Opts::default()), rest(ctx, "/profiles?select=*&limit=2000", Opts::default()), get_rarity(ctx));
    let pending = pending_res.rows::<Profile>();
    let all = members_res.rows::<Profile>();
    let needle = q.trim().to_lowercase();
    let mut list: Vec<&Profile> = all.iter()
        .filter(|m| if !role_filter.is_empty() && ["admin", "moderator", "beta", "user"].contains(&role_filter) { m.role == role_filter } else { true })
        .filter(|m| needle.is_empty() || m.username.clone().unwrap_or_default().to_lowercase().contains(&needle) || m.email.clone().unwrap_or_default().to_lowercase().contains(&needle)).collect();
    let rar = |m: &Profile| match m.badge_title.as_deref().filter(|b| !b.is_empty()) { Some(b) => rarity.get(b).copied().unwrap_or(100.0), None => 101.0 };
    list.sort_by(|a, b| role_order(&a.role).cmp(&role_order(&b.role))
        .then(rar(a).partial_cmp(&rar(b)).unwrap_or(std::cmp::Ordering::Equal))
        .then(crate::format::ms(&a.created_at).cmp(&crate::format::ms(&b.created_at)))
        .then(a.username.clone().unwrap_or_default().to_lowercase().cmp(&b.username.clone().unwrap_or_default().to_lowercase())));
    let target = if is_uuid(user_id) { all.iter().find(|m| m.id == user_id) } else { None };
    let manage = match target { Some(t) => manage_panel(ctx, me, t).await, None => html! {} };
    let role_opts = opts(&[("", "Tous les rôles"), ("admin", "Administrateurs"), ("moderator", "Modérateurs"), ("beta", "Bêta-testeurs"), ("user", "Membres")]);
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    html! {
        (manage)
        section class="ac-card" {
            h2 { "Candidatures Bêta en attente (" (pending.len()) ")" }
            @if pending.is_empty() { p class="muted" { "Aucune candidature à examiner." } } @else {
                div class="ac-list" { @for p in &pending {
                    article class="ac-item" {
                        div class="ac-meta" { b { (p.username.clone().unwrap_or_default()) } span { (p.email.clone().unwrap_or_default()) } span { (p.windows_version.clone().filter(|w| !w.is_empty()).unwrap_or_else(|| "Windows non renseigné".into())) } span { "Inscrit le " (fmt_date(Some(&p.created_at))) } }
                        p class="ac-quote" { (p.beta_motivation.clone().unwrap_or_default()) }
                        div class="ac-actions" {
                            form action="/actions/review-beta-application" method="post" { (hid("user_id", &p.id)) (hid("decision", "approve")) button type="submit" class="btn btn-primary" { "Accepter" } }
                            form action="/actions/review-beta-application" method="post" { (hid("user_id", &p.id)) (hid("decision", "reject")) button type="submit" class="btn ac-btn-danger" { "Refuser" } }
                        }
                    }
                } }
            }
        }
        section class="ac-card" {
            h2 { "Membres (" (list.len()) @if list.len() != all.len() { " sur " (all.len()) } ")" }
            form method="get" action="/admin" class="ac-form row" {
                input type="hidden" name="tab" value="members";
                label class="ac-field" { span { "Recherche (pseudo ou e-mail)" } input class="ac-input" name="q" value=(q) maxlength="80"; }
                div class="ac-field" { span { "Rôle" } (select("role", &role_opts, role_filter, "Choisir…", false, "")) }
                button type="submit" class="btn btn-primary" { "Filtrer" }
            }
            p class="muted small" { "Tri : rôle (admin → membre), puis rareté du badge affiché, puis ancienneté, puis ordre alphabétique." }
            div class="ac-list" {
                @for m in &list {
                    @let bt = m.badge_title.clone().filter(|b| !b.is_empty());
                    article class="ac-item ac-item-row" {
                        div class="ac-meta" {
                            b { (m.username.clone().unwrap_or_default()) } span { (m.email.clone().unwrap_or_default()) }
                            (pill(role_tone(&m.role), html! { (role_label(&m.role)) }))
                            (badge_pill(bt.as_deref(), bt.as_ref().and_then(|b| rarity.get(b).copied()), true))
                            @if is_banned(Some(m)) { (pill("err", html! { "Banni" })) }
                            span { (fmt_date(Some(&m.created_at))) }
                        }
                        a class="btn" href=(format!("/admin?tab=members&user={}{}{}", m.id, if q.is_empty() { String::new() } else { format!("&q={}", enc(q)) }, if role_filter.is_empty() { String::new() } else { format!("&role={role_filter}") })) { "Gérer" }
                    }
                }
                @if list.is_empty() { p class="muted" { "Aucun membre ne correspond." } }
            }
        }
    }
}

async fn manage_panel(ctx: &Ctx, me: &Profile, target: &Profile) -> Markup {
    let is_self = me.id == target.id;
    let locked = target.role == "admin" && !is_self;
    let grants_f = async { if locked { None } else { Some(rest(ctx, &format!("/user_badges?user_id=eq.{}&select=badge_id,status", target.id), Opts::default()).await) } };
    let prot_f = async { if locked || is_self { None } else { check_can_manage(ctx, me, &target.id, "delete").await } };
    let (grants, protected_msg) = tokio::join!(grants_f, prot_f);
    let state: std::collections::HashMap<String, String> = grants.map(|g| g.rows::<serde_json::Value>().iter().map(|x| (jv(x, "badge_id"), jv(x, "status"))).collect()).unwrap_or_default();
    let banned = is_banned(Some(target));
    let can_sanction = !locked && !is_self && protected_msg.is_none();
    let back = format!("/admin?tab=members&user={}", target.id);
    let uname = target.username.clone().unwrap_or_default();
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    let role_opts = opts(&[("user", "Membre"), ("beta", "Bêta-testeur"), ("moderator", "Modérateur"), ("admin", "Administrateur")]);
    let badge_opts = opts(&[("auto", "Auto"), ("granted", "Accordé"), ("blocked", "Bloqué")]);
    html! {
        section class="ac-card vip" id="manage" {
            div class="ac-meta" {
                h2 style="margin:0" { "Gérer : " (uname) (if is_self { " (toi)" } else { "" }) }
                (pill(role_tone(&target.role), html! { (role_label(&target.role)) }))
                @if banned { (pill("err", html! { (if target.ban_permanent { "Banni définitivement".to_string() } else { format!("Banni jusqu’au {}", fmt_date_time(target.banned_until.as_deref())) }) })) }
                @if !uname.is_empty() { a href=(format!("/u/{}", enc(&uname))) class="ac-underline" { "Voir le profil" } }
                a href="/admin?tab=members" class="muted small" { "Fermer" }
            }
            p class="muted small" { (target.email.clone().unwrap_or_default()) " · inscrit le " (fmt_date(Some(&target.created_at))) }
            @if locked { p class="ac-alert err" role="status" { "🔒 Compte d’un autre administrateur : aucune modification n’est possible depuis le panneau (chaque administrateur gère son propre compte)." } }
            @if let Some(m) = &protected_msg { p class="ac-alert err" role="status" { (m) " Seuls le profil et les badges peuvent être modifiés." } }
            @if !locked && !is_self && protected_msg.is_none() {
                form action="/actions/update-role" method="post" class="ac-form row" {
                    (hid("user_id", &target.id))
                    div class="ac-field" { span { "Rôle" } (select("role", &role_opts, &target.role, "Choisir…", false, "")) }
                    button type="submit" class="btn btn-primary" { "Changer le rôle" }
                }
            }
            @if !locked {
                details class="ac-edit" data-anim-details {
                    summary { "Modifier le profil (pseudo, bio, infos)" }
                    form action="/actions/admin-update-profile" method="post" class="ac-form" style="margin-top:.6rem" {
                        (hid("user_id", &target.id))
                        div class="ac-row-split" {
                            label class="ac-field" { span { "Pseudo" } input class="ac-input" name="username" value=(uname) minlength="3" maxlength="24" required; }
                            label class="ac-field" { span { "Version de Windows" } input class="ac-input" name="windows_version" value=(target.windows_version.clone().unwrap_or_default()) maxlength="120"; }
                        }
                        label class="ac-field" { span { "Bio" } textarea class="ac-input" name="bio" maxlength="500" style="min-height:80px" { (target.bio.clone().unwrap_or_default()) } }
                        (pc_fields(Some(&target.pc_config)))
                        div { button type="submit" class="btn btn-primary" { "Enregistrer le profil" } }
                    }
                }
                details class="ac-edit" data-anim-details {
                    summary { "Badges (bloquer, débloquer, accorder)" }
                    form action="/actions/set-badges" method="post" class="ac-form" style="margin-top:.6rem" {
                        (hid("user_id", &target.id))
                        p class="muted small" { "Auto : selon les conditions du badge · Accordé : débloqué par un admin · Bloqué : impossible à obtenir. Les admins ont tous les badges par défaut." }
                        div class="ac-badge-admin" { @for b in BADGES.iter() { div class="ac-field" { span { (b.emoji) " " (b.label) } (select(&format!("badge_{}", b.id), &badge_opts, state.get(b.id).map(|s| s.as_str()).unwrap_or("auto"), "Choisir…", false, "")) } } }
                        div { button type="submit" class="btn btn-primary" { "Enregistrer les badges" } }
                    }
                }
            }
            @if can_sanction {
                details class="ac-edit" data-anim-details {
                    summary { (if banned { "Bannissement en cours : nouvelle sanction ou levée" } else { "Bannir ce compte" }) }
                    @if banned { @if let Some(r) = target.ban_reason.as_deref().filter(|r| !r.is_empty()) { p class="muted small" style="margin-top:.5rem" { "Motif actuel : " (r) } } }
                    (ban_form(&target.id, false, &back))
                    @if banned { form action="/actions/unban-user" method="post" style="margin-top:.5rem" { (hid("user_id", &target.id)) button type="submit" class="btn btn-primary" { "Débannir" } } }
                }
                details class="ac-revoke" data-anim-details {
                    summary { "Supprimer définitivement ce compte" }
                    p class="muted small" { "Irréversible : le compte, son profil, ses bugs, idées, messages et votes sont effacés." }
                    form action="/actions/delete-account" method="post" { (hid("user_id", &target.id)) button type="submit" class="btn ac-btn-danger" { "Confirmer la suppression du compte" } }
                }
            }
        }
    }
}

pub fn changelog_fields(c: Option<&serde_json::Value>, default_app: &str) -> Markup {
    let g = |k: &str| c.map(|c| jv(c, k)).unwrap_or_default();
    let type_opts = opts(&[("major", "Majeure"), ("minor", "Mineure"), ("patch", "Correctif"), ("hotfix", "Hotfix"), ("beta", "Bêta")]);
    let chan_opts = opts(&[("stable", "Stable (public)"), ("beta", "Bêta (réservé aux bêta-testeurs)")]);
    let rt = c.and_then(|c| jo(c, "release_type")).unwrap_or_else(|| "minor".into());
    let ch = c.and_then(|c| jo(c, "channel")).unwrap_or_else(|| "stable".into());
    // application concernée (les anciennes lignes sans colonne `app` sont des versions de Skript Draft)
    let mut app_opts: Vec<(String, String)> = crate::data::get_all_logiciels().iter().map(|a| (a.slug.clone(), a.nom.clone())).collect();
    app_opts.push(("site".to_string(), "Site internet".to_string()));
    let app_val = c.and_then(|c| jo(c, "app")).unwrap_or_else(|| if default_app.is_empty() { crate::data::DB_APP_SLUG.to_string() } else { default_app.to_string() });
    html! {
        div class="ac-row-split" {
            div class="ac-field" { span { "Application" } (select("app", &app_opts, &app_val, "Choisir l’application…", false, "")) }
            label class="ac-field" { span { "Version" } input class="ac-input" name="version" value=(g("version")) placeholder="1.4.0" maxlength="30" required; }
            label class="ac-field" { span { "Titre" } input class="ac-input" name="title" value=(g("title")) maxlength="140" required; }
            div class="ac-field" { span { "Type" } (select("release_type", &type_opts, &rt, "Choisir…", false, "")) }
            div class="ac-field" { span { "Canal" } (select("channel", &chan_opts, &ch, "Choisir…", false, "")) }
            label class="ac-field" { span { "Date de publication " (if c.is_some() { "" } else { "(facultatif)" }) } input class="ac-input" type="datetime-local" name="published_at" value=(if c.is_some() { to_input_date_time(&g("published_at")) } else { String::new() }); }
        }
        p class="muted small" { b { "Liens de téléchargement" } " : les deux liens Windows sont obligatoires pour publier la version d’une application (le site internet n’en a pas besoin) ; macOS et Linux sont facultatifs. Les systèmes compatibles affichés sur le site se déduisent des liens fournis." }
        div class="ac-row-split" {
            label class="ac-field" { span { "Windows — setup (installateur) *" } input class="ac-input" type="url" name="download_url" value=(g("download_url")) placeholder="https://github.com/…/Setup.exe" maxlength="500"; }
            label class="ac-field" { span { "Windows — version portable *" } input class="ac-input" type="url" name="portable_url" value=(g("portable_url")) placeholder="https://github.com/…/Portable.exe" maxlength="500"; }
        }
        div class="ac-row-split" {
            label class="ac-field" { span { "macOS — setup (facultatif)" } input class="ac-input" type="url" name="mac_url" value=(g("mac_url")) placeholder="https://github.com/…/App.dmg" maxlength="500"; }
            label class="ac-field" { span { "macOS — version portable (facultatif)" } input class="ac-input" type="url" name="mac_portable_url" value=(g("mac_portable_url")) placeholder="https://github.com/…/App-portable.zip" maxlength="500"; }
        }
        div class="ac-row-split" {
            label class="ac-field" { span { "Linux — setup (facultatif)" } input class="ac-input" type="url" name="linux_url" value=(g("linux_url")) placeholder="https://github.com/…/App.deb" maxlength="500"; }
            label class="ac-field" { span { "Linux — version portable (facultatif)" } input class="ac-input" type="url" name="linux_portable_url" value=(g("linux_portable_url")) placeholder="https://github.com/…/App.AppImage" maxlength="500"; }
        }
        label class="ac-field" {
            span { "Contenu (« ## Nouveautés », « ## Modifications », « ## Corrections » puis une puce « - » par ligne)" }
            textarea class="ac-input" name="content" maxlength="10000" placeholder="## Nouveautés\n- Palette de commandes\n## Corrections\n- Correction du PDF" { (g("content")) }
        }
    }
}

/// Menu déroulant au style du site (ouverture et fermeture animées, clavier).
fn dropdown(name: &str, label: &str, options: &[(String, String)]) -> Markup {
    html! {
        div class="dd" data-dd=(name) {
            span class="dd-label" { (label) }
            button type="button" class="dd-btn" aria-haspopup="listbox" aria-expanded="false" { span { (options[0].1) } i aria-hidden="true" { "▾" } }
            ul class="dd-menu" role="listbox" aria-label=(label) {
                @for (k, (value, text)) in options.iter().enumerate() {
                    li role="option" tabindex="-1" data-value=(value) aria-selected=(if k == 0 { "true" } else { "false" }) { (text) }
                }
            }
        }
    }
}

fn download_chart(data: &serde_json::Value, error: Option<&str>) -> Markup {
    let list = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    let mut apps = list(&[("", "Toutes les applications")]);
    apps.extend(crate::data::get_all_logiciels().iter().filter(|a| !a.versions.is_empty()).map(|a| (a.slug.clone(), a.nom.clone())));
    html! {
        section class="ac-card dl-stats" data-dl-stats=(data.to_string()) {
            h3 { "Statistiques des téléchargements" }
            div class="dd-row" {
                (dropdown("period", "Période", &list(&[("24h", "24 heures"), ("7d", "1 semaine"), ("30d", "1 mois"), ("1y", "1 an")])))
                (dropdown("app", "Application", &apps))
                (dropdown("os", "Système", &list(&[("", "Tous OS"), ("Windows", "Windows"), ("macOS", "macOS"), ("Linux", "Linux")])))
                (dropdown("kind", "Type", &list(&[("", "Tout"), ("Setup", "Setup"), ("Portable", "Portable")])))
            }
            div class="dl-figures" {
                p { b data-dl-total { "0" } span { "téléchargements depuis toujours" } }
                p { b data-dl-period { "0" } span { "sur la période choisie" } }
            }
            div class="dl-chart" data-dl-chart role="img" aria-label="Téléchargements sur la période" {}
            @if let Some(e) = error { p class="ac-warn" role="alert" { "Historique indisponible : " (e) } }
            p class="muted small" { "L’historique commence à la mise en place de la 4.11 : GitHub ne date pas les téléchargements passés. Un relevé toutes les 2 heures, heure de Paris." }
        }
    }
}

async fn downloads_tab(ctx: &Ctx) -> Markup {
    use crate::downloads::{tally, KINDS};
    use crate::download_stats as stats;
    let res = rest(ctx, "/changelogs?order=published_at.desc&limit=500", Opts::default()).await;
    let versions = stats::versions_from(&res.rows::<serde_json::Value>());
    let (tagged, errors) = stats::read_assets(&versions).await;
    // un relevé à l'ouverture de l'onglet, en plus de ceux toutes les 2 heures
    let items = stats::classify(&versions, &tagged);
    let now = chrono::Utc::now();
    let history = match stats::record(&items).await { Ok(()) => stats::events(now).await, Err(e) => Err(e) };
    let data = stats::payload(&items, history.as_deref().unwrap_or(&[]), now);
    let history_error = history.err();
    let assets: Vec<crate::downloads::Asset> = tagged.into_iter().map(|(_, a)| a).collect();
    let (rows, others) = tally(&versions, &assets);
    let apps: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.app.as_str()).collect();
    let total: u64 = assets.iter().map(|a| a.count).sum();
    html! {
        section class="ac-card" {
            h2 { "Téléchargements" }
            p class="muted small" { "Compteurs des Releases GitHub, tous les téléchargements depuis la publication de chaque fichier. « — » : pas de fichier, ou fichier hébergé ailleurs que sur GitHub." }
            @for e in &errors { p class="ac-warn" role="alert" { "Lecture impossible — " (e) } }
            @if errors.is_empty() { p { b { (total) } " fichiers téléchargés au total sur GitHub, fichiers annexes compris" } }
        }
        (download_chart(&data, history_error.as_deref()))
        @for app in apps {
            details class="ac-card dl-app" data-anim-details {
                summary { (scope_label(app)) span class="muted" { " · " (rows.iter().filter(|r| r.app == app).map(|r| r.total()).sum::<u64>()) " téléchargements" } }
                div class="dl-table" {
                    table {
                        thead { tr { th { "Version" } @for (os, kind) in KINDS { th { (os) br; (kind) } } th { "Total" } } }
                        tbody {
                            @for r in rows.iter().filter(|r| r.app == app) {
                                tr {
                                    th scope="row" { (r.version) @if r.channel == "beta" { " " (pill("violet", html! { "Bêta" })) } }
                                    @for c in r.counts { td { @if let Some(n) = c { (n) } @else { span class="muted" { "—" } } } }
                                    td { b { (r.total()) } }
                                }
                            }
                        }
                    }
                }
            }
        }
        @if !others.is_empty() {
            section class="ac-card" {
                h3 { "Autres fichiers publiés sur GitHub" }
                div class="dl-table" {
                    table {
                        thead { tr { th { "Release" } th { "Fichier" } th { "Téléchargements" } } }
                        tbody { @for a in &others { tr { th scope="row" { (a.tag) } td { (a.name) } td { (a.count) } } } }
                    }
                }
            }
        }
    }
}

async fn changelogs_tab(ctx: &Ctx, app_f: &str, cfg_open: &str) -> Markup {
    let filt = if app_f.is_empty() { String::new() } else { format!("&app=eq.{app_f}") };
    let res = rest(ctx, &format!("/changelogs?order=published_at.desc&limit=100{filt}"), Opts::default()).await;
    let items = res.rows::<serde_json::Value>();
    let cfg_card = config_card(ctx, if cfg_open.is_empty() { app_f } else { cfg_open }).await;
    html! {
        (super::admin2::admin_chips("changelogs", app_f, false))
        section class="ac-card" {
            h2 { "Publier une version" }
            p class="muted small" { "Une version " b { "majeure stable" } " envoie un e-mail à tous les membres qui l’ont activé ; une version du canal " b { "bêta" } " en envoie un à tous les bêta-testeurs concernés." }
            form action="/actions/create-changelog" method="post" class="ac-form" { (changelog_fields(None, app_f)) div { button type="submit" class="btn btn-primary" { "Publier" } } }
        }
        (cfg_card)
        section class="ac-card" {
            h2 { "Versions publiées (" (items.len()) ")" }
            @if items.is_empty() { p class="muted" { "Aucune version pour l’instant." } } @else {
                div class="ac-list" { @for c in &items {
                    @let beta = jv(c, "channel") == "beta";
                    @let published = c.get("is_published").and_then(|v| v.as_bool()).unwrap_or(false);
                    article class="ac-item" {
                        div class="ac-meta" {
                            (pill("neutral", html! { (scope_label(&jo(c, "app").unwrap_or_else(|| crate::data::DB_APP_SLUG.to_string()))) }))
                            (pill(if beta { "violet" } else { "ok" }, html! { (if beta { "Bêta" } else { "Stable" }) }))
                            (pill("neutral", html! { (release_type_label(&jv(c, "release_type"))) }))
                            b { "v" (jv(c, "version")) }
                            @if !published { (pill("warn", html! { "Brouillon" })) }
                            span { (fmt_date_time(Some(&jv(c, "published_at")))) }
                        }
                        h4 { (jv(c, "title")) }
                        details class="ac-edit" data-anim-details {
                            summary { "Modifier cette version" }
                            form action="/actions/update-changelog" method="post" class="ac-form" style="margin-top:.6rem" {
                                input type="hidden" name="id" value=(jv(c, "id"));
                                (changelog_fields(Some(c), ""))
                                label class="ac-check" { input type="checkbox" name="is_published" checked[published]; " Publiée (décoche pour la masquer sans la supprimer)" }
                                div { button type="submit" class="btn btn-primary" { "Enregistrer les modifications" } }
                            }
                        }
                        form action="/actions/delete-changelog" method="post" { input type="hidden" name="id" value=(jv(c, "id")); button type="submit" class="btn ac-btn-danger" { "Supprimer" } }
                    }
                } }
            }
        }
    }
}

/// Configurations minimale et recommandée : un formulaire séparé pour chacune, élément par élément.
/// Un champ vide ou identique à la valeur par défaut revient à la valeur par défaut.
async fn config_card(ctx: &Ctx, open: &str) -> Markup {
    let rows = crate::app_data::fetch_config_overrides(ctx).await;
    let apps = crate::data::get_all_logiciels();
    html! {
        section class="ac-card" {
            h2 { "Configurations minimale et recommandée" }
            p class="muted small" { "Affichées ensemble en bas de la page de présentation et sur l’écran de téléchargement de chaque application. Chacune s’enregistre séparément : laisse un champ vide pour rétablir la valeur par défaut ; un élément vide partout n’est pas affiché." }
            div class="ac-list" {
                @for a in apps.iter() {
                    details data-anim-details id=(format!("cfg-{}", a.slug)) class="ac-edit" open[a.slug == open] {
                        summary { (a.nom) }
                        @for kind in crate::data::CfgKind::ALL {
                            form action="/actions/save-app-config" method="post" class="ac-form" style="margin-top:.9rem" {
                                input type="hidden" name="app" value=(a.slug);
                                input type="hidden" name="kind" value=(kind.code());
                                h4 style="margin:0" { (kind.title()) }
                                @for (key, label, val) in &crate::app_data::effective_config(a, &rows, kind) {
                                    label class="ac-field" { span { (label) } input class="ac-input" name=(format!("cfg_{key}")) value=(val) maxlength="300" placeholder="(non renseigné)"; }
                                }
                                div { button type="submit" class="btn btn-primary" { "Enregistrer la " (kind.title().to_lowercase()) } }
                            }
                        }
                    }
                }
            }
        }
    }
}
