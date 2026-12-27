//! /dashboard, /settings, /friends, /beta, /appeal
use super::common::*;
use crate::act::{ban_message, is_banned, redirect};
use crate::badges::{badge_by_id, badge_tier, fmt_pct, BADGES};
use crate::components::*;
use crate::ctx::Ctx;
use crate::format::{beta_retry_date, enc, fmt_date, role_label};
use crate::sb::{get_current_profile, get_current_user, rest, Opts};
use crate::ui::{flash, render, Page};
use crate::users::{get_rarity, get_user_stats};
use axum::response::Response;
use maud::{html, Markup};

fn retry_str(r: chrono::DateTime<chrono::Utc>) -> String { fmt_date(Some(&r.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())) }

pub async fn dashboard(ctx: &Ctx, q: &Q) -> Response {
    let Some(profile) = get_current_profile(ctx).await else {
        let Some(user) = get_current_user(ctx).await else { return crate::act::go("/login", "error", "Connecte-toi pour accéder à ton profil.") };
        let probe = rest(ctx, &format!("/profiles?id=eq.{}&select=id", user.id), Opts::default()).await;
        let body = html! {
            div class="ac-wrap page-in" {
                section class="panel" {
                    h1 { "Profil introuvable" }
                    p class="muted" { "Ton compte existe, mais son profil n’a pas pu être chargé. Envoie-moi le détail technique ci-dessous." }
                    p class="ac-alert err" style="word-break:break-word" {
                        "Compte : " (user.email) " (" (user.id) ")" br;
                        "Lecture de la table profiles : HTTP " (probe.status) " — " (probe.error.clone().unwrap_or_else(|| "requête réussie mais aucune ligne pour cet identifiant".into()))
                    }
                    form action="/actions/logout" method="post" { button type="submit" class="btn" { "Se déconnecter" } }
                }
            }
        };
        return render(ctx, Page::titled("Profil", body)).await;
    };
    let (rarity, stats) = tokio::join!(get_rarity(ctx), get_user_stats(ctx, &profile.id));
    let is_vip = profile.role == "beta" || profile.role == "admin";
    let retry = beta_retry_date(profile.beta_rejected_at.as_deref());
    let can_apply = profile.role == "user" && (profile.beta_status == "none" || (profile.beta_status == "rejected" && retry.is_none()));
    let is_staff = profile.role == "admin" || profile.role == "moderator";
    let name = profile.username.clone().unwrap_or_else(|| "Membre".into());
    let bt = profile.badge_title.clone().filter(|b| !b.is_empty());
    let body = html! {
        div class="ac-wrap page-in" {
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            @if is_banned(Some(&profile)) { p class="ac-alert err" role="alert" { (ban_message(&profile)) } }
            section class="panel" id="profil" {
                div class="ac-head" {
                    div class="grow" {
                        h1 { (name) }
                        p class="muted" { (profile.email.clone().unwrap_or_default()) }
                        div class="ac-badges" {
                            (pill(role_tone(&profile.role), html! { (role_label(&profile.role)) }))
                            (badge_pill(bt.as_deref(), bt.as_ref().and_then(|b| rarity.get(b).copied()), true))
                            span class="muted small" { "Membre depuis le " (fmt_date(Some(&profile.created_at))) }
                        }
                        @if let Some(b) = profile.bio.as_deref().filter(|b| !b.is_empty()) { p class="ac-bio" { (b) } }
                    }
                    div class="ac-actions" {
                        a class="btn btn-primary" href="/settings" { "Paramètres" }
                        a class="btn" href=(format!("/u/{}", enc(&name))) { "Mon profil public" }
                        form action="/actions/logout" method="post" { button type="submit" class="btn" { "Se déconnecter" } }
                    }
                }
            }
            section class="ac-card" { h2 { "Mes statistiques" } (stats_grid(stats.as_ref(), true)) }
            section class="ac-links" aria-label="Accès rapides" {
                a href="/settings" class="ac-link-card" { b { "⚙️ Paramètres" } span { "Pseudo, bio, config PC, badge, mot de passe, thème, notifications" } }
                a href="/friends" class="ac-link-card" { b { "👥 Mes amis" } span { "Demandes, liste d’amis, confidentialité" } }
                a href="/help" class="ac-link-card" { b { "💬 Forum d’aide" } span { "Poser une question ou aider les autres" } }
                a href="/bug" class="ac-link-card" { b { "🐞 Signaler un bug" } span { "Version, config PC et description" } }
                a href="/roadmap" class="ac-link-card" { b { "💡 Boîte à idées" } span { "Proposer et voter pour des fonctionnalités" } }
                @if is_vip { a href="/beta" class="ac-link-card vip" { b { "🧪 Zone bêta" } span { "Versions bêta et bugs de la bêta" } } }
                @if is_staff { a href="/admin" class="ac-link-card vip" { b { "🛡️ " (if profile.role == "admin" { "Administration" } else { "Modération" }) } span { "Panneau de gestion" } } }
            }
            section class=(format!("ac-card{}", if is_vip { " vip" } else { "" })) id="beta" {
                h2 { "Programme Bêta-Testeur" }
                @if can_apply {
                    p class="muted" { "Teste les versions en avant-première et aide à les améliorer. Dis-nous pourquoi tu veux participer." }
                    @if profile.beta_status == "rejected" { p class="muted small" { "Ta précédente candidature avait été refusée : tu peux de nouveau postuler." } }
                    form action="/actions/apply-beta" method="post" class="ac-form" {
                        label class="ac-field" { span { "Ta motivation" } textarea class="ac-input" name="motivation" minlength="20" maxlength="2000" required placeholder="Ce que tu utilises dans Skript Apps, ce que tu aimerais tester…" {} }
                        button type="submit" class="btn btn-primary" { "Postuler au programme Bêta" }
                    }
                }
                @if profile.beta_status == "pending" { p class="ac-alert ok" role="status" { "⏳ Candidature en cours d’examen par l’administrateur. Tu recevras une réponse par e-mail." } }
                @if profile.role == "user" && profile.beta_status == "rejected" { @if let Some(r) = retry { p class="ac-alert err" role="status" { "Ta candidature a été refusée. Tu pourras postuler à nouveau à partir du " (retry_str(r)) "." } } }
                @if is_vip {
                    p class="muted" { "Tu fais partie du programme. " a href="/beta" class="ac-underline" { "Ouvrir la zone Bêta-Testeur" } }
                    @if profile.role == "beta" {
                        details class="ac-revoke" {
                            summary { "Révoquer mon titre de bêta-testeur" }
                            p class="muted small" { "Tu perdras l’accès aux versions bêta. Tu pourras postuler à nouveau plus tard." }
                            form action="/actions/revoke-beta" method="post" { button type="submit" class="btn ac-btn-danger" { "Confirmer la révocation" } }
                        }
                    }
                }
            }
        }
    };
    render(ctx, Page::titled("Profil", body)).await
}

fn jo(v: &serde_json::Value, k: &str) -> Option<String> { v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from) }
fn jv(v: &serde_json::Value, k: &str) -> String { v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string() }

pub fn theme_switch() -> Markup {
    html! { div class="seg-group theme" role="group" aria-label="Thème" data-theme-switch { @for (m, l) in [("light", "Clair"), ("dark", "Sombre"), ("amoled", "AMOLED")] { button type="button" class="seg" data-mode=(m) { (l) } } } }
}

pub fn beta_download_link(href: &str, class: &str, locked: bool, children: Markup) -> Markup {
    if locked { html! { span class=(format!("{class} is-locked")) aria-disabled="true" title="Temporairement indisponible" { (children) } } }
    else { html! { a href=(href) class=(format!("{class} dl-btn")) data-beta-dl { (children) } } }
}

pub async fn settings(ctx: &Ctx, q: &Q) -> Response {
    let Some(profile) = get_current_profile(ctx).await else { return crate::act::go("/login?next=/settings", "error", "Connecte-toi pour accéder aux paramètres.") };
    let (rarity, unlocked, blocked_res) = tokio::join!(get_rarity(ctx), crate::users::get_badges_of(ctx, &profile.id), rest(ctx, &format!("/user_badges?user_id=eq.{}&status=eq.blocked&select=badge_id", profile.id), Opts::default()));
    let blocked: Vec<String> = blocked_res.rows::<serde_json::Value>().iter().map(|b| jv(b, "badge_id")).collect();
    let tabs = [("profil", "Profil"), ("badges", "Badges"), ("notifications", "Notifications"), ("confidentialite", "Confidentialité"), ("apparence", "Apparence"), ("securite", "Sécurité")];
    let vis = opts(&[("public", "Tout le monde"), ("friends", "Mes amis uniquement"), ("private", "Personne (moi seul)")]);
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Paramètres du compte" } nav class="ac-tabs" aria-label="Sections" { @for (id, l) in tabs { a href=(format!("#{id}")) class="ac-tab" { (l) } } } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            @if is_banned(Some(&profile)) { p class="ac-alert err" role="alert" { (ban_message(&profile)) } }
            section class="ac-card" id="profil" {
                h2 { "Profil" }
                form action="/actions/update-profile" method="post" class="ac-form" {
                    div class="ac-row-split" {
                        label class="ac-field" { span { "Pseudo (lettres, chiffres, . _ -)" } input class="ac-input" name="username" value=(profile.username.clone().unwrap_or_default()) minlength="3" maxlength="24" pattern="[A-Za-z0-9._\\-]{3,24}" required; }
                        label class="ac-field" { span { "Version de Windows" } input class="ac-input" name="windows_version" value=(profile.windows_version.clone().unwrap_or_default()) maxlength="120" placeholder="Windows 11 24H2"; }
                    }
                    label class="ac-field" { span { "Bio (500 caractères max.)" } textarea class="ac-input" name="bio" maxlength="500" style="min-height:90px" { (profile.bio.clone().unwrap_or_default()) } }
                    (pc_fields(Some(&profile.pc_config)))
                    div { button type="submit" class="btn btn-primary" { "Enregistrer le profil" } }
                }
            }
            section class="ac-card" id="badges" {
                h2 { "Badge affiché" }
                p class="muted small" { "Choisis le badge affiché sur ton profil parmi ceux que tu as débloqués. Le pourcentage indique la part des comptes qui le possèdent." }
                div class="ac-badge-grid" {
                    @for b in BADGES.iter() {
                        @let is_on = unlocked.iter().any(|u| u == b.id);
                        @let is_blocked = blocked.iter().any(|u| u == b.id);
                        @let pct = rarity.get(b.id).copied().unwrap_or(0.0);
                        @let equipped = profile.badge_title.as_deref() == Some(b.id);
                        article class=(format!("ac-badge-card{}{}", if is_on { " on" } else { " off" }, if equipped { " equipped" } else { "" })) {
                            div class="ac-badge-top" { (badge_pill(Some(b.id), Some(pct), true)) }
                            p class="muted small" { (b.condition) }
                            p class="small" { (if is_blocked { "⛔ Bloqué par un administrateur" } else if is_on { "✅ Débloqué" } else { "🔒 Verrouillé" }) " · " span class=(format!("tier-{}", badge_tier(b.id, Some(pct)))) { (fmt_pct(pct)) " des comptes" } }
                            @if is_on && !equipped { form action="/actions/equip-badge" method="post" { input type="hidden" name="badge_id" value=(b.id); button type="submit" class="btn" { "Équiper" } } }
                            @if equipped { form action="/actions/equip-badge" method="post" { input type="hidden" name="badge_id" value=""; button type="submit" class="btn" { "Retirer (équipé)" } } }
                        }
                    }
                }
            }
            section class="ac-card" id="notifications" {
                h2 { "Notifications par e-mail" }
                form action="/actions/update-notifications" method="post" class="ac-form" {
                    label class="ac-check" { input type="checkbox" name="notify_major" checked[profile.notify_major]; " Recevoir un e-mail à chaque mise à jour majeure" }
                    label class="ac-check" { input type="checkbox" name="notify_beta" checked[profile.notify_beta]; " Bêta-testeurs : recevoir un e-mail à chaque nouvelle bêta" }
                    div { button type="submit" class="btn btn-primary" { "Enregistrer" } }
                }
            }
            section class="ac-card" id="confidentialite" {
                h2 { "Confidentialité" }
                form action="/actions/update-privacy" method="post" class="ac-form" {
                    label class="ac-check" { input type="checkbox" name="show_config" checked[profile.show_config]; " Afficher ma version de Windows et ma configuration PC sur mon profil public" }
                    div class="ac-field" style="max-width:360px" { span { "Qui peut voir ma liste d’amis ?" } (select("friends_visibility", &vis, &profile.friends_visibility, "Choisir…", false, "")) }
                    div { button type="submit" class="btn btn-primary" { "Enregistrer" } }
                }
            }
            section class="ac-card ac-settings-theme" id="apparence" { h2 { "Apparence" } p class="muted small" { "Thème du site : clair, sombre ou AMOLED." } (theme_switch()) }
            section class="ac-card" id="securite" {
                h2 { "Changer mon mot de passe" }
                form action="/actions/change-password" method="post" class="ac-form" {
                    div class="ac-row-split ac-row-top" {
                        label class="ac-field" { span { "Mot de passe actuel" } (password_input(Pw { name: "current_password", autocomplete: "current-password", required: true, ..Default::default() })) }
                        label class="ac-field" { span { "Nouveau mot de passe" } (password_input(Pw { name: "new_password", autocomplete: "new-password", required: true, minlength: Some(8), rules: true })) }
                        label class="ac-field" { span { "Confirmer le nouveau" } (password_input(Pw { name: "confirm_password", autocomplete: "new-password", required: true, minlength: Some(8), rules: false })) }
                    }
                    div { button type="submit" class="btn btn-primary" { "Modifier le mot de passe" } }
                }
            }
        }
    };
    render(ctx, Page::titled("Paramètres", body)).await
}

pub async fn friends(ctx: &Ctx, q: &Q) -> Response {
    let Some(me) = get_current_profile(ctx).await else { return crate::act::go("/login?next=/friends", "error", "Connecte-toi pour gérer tes amis.") };
    let r = rest(ctx, &format!("/friendships?select=*&or=(requester.eq.{},addressee.eq.{})&order=created_at.desc", me.id, me.id), Opts::default()).await;
    let rows = r.rows::<serde_json::Value>();
    let ids: Vec<Option<String>> = rows.iter().flat_map(|f| [Some(jv(f, "requester")), Some(jv(f, "addressee"))]).collect();
    let names = crate::users::fetch_usernames(ctx, &ids).await;
    let other = |f: &serde_json::Value| { let r = jv(f, "requester"); if r == me.id { jv(f, "addressee") } else { r } };
    let uname = |f: &serde_json::Value| names.get(&other(f)).cloned();
    let friends: Vec<_> = rows.iter().filter(|f| jv(f, "status") == "accepted").collect();
    let incoming: Vec<_> = rows.iter().filter(|f| jv(f, "status") == "pending" && jv(f, "addressee") == me.id).collect();
    let outgoing: Vec<_> = rows.iter().filter(|f| jv(f, "status") == "pending" && jv(f, "requester") == me.id).collect();
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Mes amis" } p class="muted" { "Qui peut voir ta liste d’amis se règle dans Paramètres › Confidentialité." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                h2 { "Ajouter un ami" }
                form action="/actions/send-friend-request-by-name" method="post" class="ac-form row" {
                    label class="ac-field" { span { "Pseudo exact" } input class="ac-input" name="username" maxlength="24" required; }
                    button type="submit" class="btn btn-primary" { "Envoyer la demande" }
                }
            }
            @if !incoming.is_empty() {
                section class="ac-card vip" {
                    h2 { "Demandes reçues (" (incoming.len()) ")" }
                    div class="ac-list" { @for f in &incoming {
                        article class="ac-item" {
                            div class="ac-meta" { (user_link(uname(f).as_deref(), "")) span { (fmt_date(Some(&jv(f, "created_at")))) } }
                            div class="ac-actions" {
                                form action="/actions/respond-friend-request" method="post" { (hid("id", &jv(f, "id"))) (hid("decision", "accept")) button type="submit" class="btn btn-primary" { "Accepter" } }
                                form action="/actions/respond-friend-request" method="post" { (hid("id", &jv(f, "id"))) (hid("decision", "decline")) button type="submit" class="btn ac-btn-danger" { "Refuser" } }
                            }
                        }
                    } }
                }
            }
            section class="ac-card" {
                h2 { "Mes amis (" (friends.len()) ")" }
                @if friends.is_empty() { p class="muted" { "Pas encore d’amis." } } @else {
                    div class="ac-list" { @for f in &friends { article class="ac-item ac-item-row" { (user_link(uname(f).as_deref(), "")) form action="/actions/remove-friend" method="post" { (hid("id", &jv(f, "id"))) button type="submit" class="btn ac-btn-danger" { "Retirer" } } } } }
                }
            }
            @if !outgoing.is_empty() {
                section class="ac-card" {
                    h2 { "Demandes envoyées (" (outgoing.len()) ")" }
                    div class="ac-list" { @for f in &outgoing { article class="ac-item ac-item-row" { (user_link(uname(f).as_deref(), "")) form action="/actions/remove-friend" method="post" { (hid("id", &jv(f, "id"))) button type="submit" class="btn" { "Annuler" } } } } }
                }
            }
        }
    };
    render(ctx, Page::titled("Mes amis", body)).await
}

pub async fn beta(ctx: &Ctx, q: &Q) -> Response {
    let Some(profile) = get_current_profile(ctx).await else { return crate::act::go("/login?next=/beta", "error", "Connecte-toi pour accéder à la zone bêta.") };
    if profile.role != "beta" && profile.role != "admin" { return crate::act::go("/dashboard", "error", "La zone bêta est réservée aux bêta-testeurs. Postule depuis ton profil."); }
    // sans ?app : « Toutes les bêtas » (ordre chronologique, la plus récente en haut) ; avec ?app=slug : une seule application
    let app_f = { let a = opt(q, "app").unwrap_or_default(); if crate::data::get_logiciel_by_slug(&a).is_some() { a } else { String::new() } };
    let res = rest(ctx, "/changelogs?channel=eq.beta&is_published=eq.true&order=published_at.desc&limit=200", Opts::default()).await;
    let all = res.rows::<serde_json::Value>();
    let row_app = |v: &serde_json::Value| jo(v, "app").unwrap_or_else(|| crate::data::DB_APP_SLUG.to_string());
    let mut chip_slugs: Vec<String> = vec![];
    for v in &all { let a = row_app(v); if !chip_slugs.contains(&a) { chip_slugs.push(a); } }
    if !app_f.is_empty() && !chip_slugs.contains(&app_f) { chip_slugs.push(app_f.clone()); }
    let chip_list: Vec<(String, String)> = chip_slugs.iter().filter_map(|sl| crate::data::get_logiciel_by_slug(sl).map(|a| (a.slug.clone(), a.court.clone()))).collect();
    let items: Vec<serde_json::Value> = all.into_iter().filter(|v| app_f.is_empty() || row_app(v) == app_f).collect();
    // restrictions et versions stables de chaque application affichée
    let mut per_app: Vec<(String, crate::locks::AppLocks, Vec<String>)> = vec![];
    for v in &items {
        let a = row_app(v);
        if !per_app.iter().any(|x| x.0 == a) {
            let l = crate::locks::get_app_locks(ctx, &a).await;
            let st = crate::app_data::get_public_versions(ctx, &a).await;
            per_app.push((a, l, st));
        }
    }
    let sel = if app_f.is_empty() { None } else { crate::data::get_logiciel_by_slug(&app_f) };
    let sel_locks = match sel { Some(a) => Some(crate::locks::get_app_locks(ctx, &a.slug).await), None => None };
    let sel_versions: Vec<String> = match sel { Some(a) => crate::app_data::get_beta_versions(ctx, &a.slug).await, None => vec![] };
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Zone Bêta-Testeur" } p class="muted" { "Versions bêta exclusives et notes de version. Merci de ne pas partager ces liens." } } a class="btn" href="/dashboard" { "Retour au profil" } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            (app_chips("/beta", &app_f, "Toutes les bêtas", &chip_list))
            section class="ac-card vip" {
                h2 { @if let Some(a) = sel { "Versions bêta de " (a.nom) } @else { "Toutes les bêtas" } }
                @if items.is_empty() { p class="muted" { @if let Some(a) = sel { "Aucune version bêta publiée pour l’instant pour " (a.nom) "." } @else { "Aucune version bêta publiée pour l’instant." } } } @else {
                    div class="ac-list" { @for v in &items {
                        @let a_slug = row_app(v);
                        @let pa = per_app.iter().find(|x| x.0 == a_slug);
                        @let dl_beta = pa.map(|x| x.1.dl_beta).unwrap_or(false);
                        @let sup = match pa { Some(x) => crate::app_data::beta_superseded_by(&jv(v, "version"), &x.2), None => None };
                        article class=(format!("ac-item{}", if sup.is_some() { " outdated" } else { "" })) {
                            div class="ac-meta" {
                                @if let Some(a) = crate::data::get_logiciel_by_slug(&a_slug) { (pill("neutral", html! { (a.nom) })) }
                                (pill("violet", html! { "v" (jv(v, "version")) })) (pill("neutral", html! { (crate::format::release_type_label(&jv(v, "release_type"))) })) span { (fmt_date(Some(&jv(v, "published_at")))) }
                            }
                            h3 { (jv(v, "title")) }
                            @if let Some(s) = &sup { p class="ac-warn strong" role="alert" { "🚫 La version stable " (s) " est sortie, alors que cette bêta n’est pas stable : son téléchargement n’est pas recommandé. Passe plutôt sur la version stable." } }
                            p class="ac-warn" role="note" { "⚠️ Version non stable, téléchargement non recommandé si vous avez des fichiers importants : une perte de données peut arriver sur une version bêta." }
                            (text_block(Some(&jv(v, "content"))))
                            div class="ac-actions" {
                                @for (os, setup, portable) in row_os_links(v) {
                                    @if let Some(u) = setup { (beta_download_link(&u, if os == "Windows" { "btn btn-primary" } else { "btn" }, dl_beta, html! { (os) " · Installateur" })) }
                                    @if let Some(u) = portable { (beta_download_link(&u, "btn", dl_beta, html! { (os) " · Version portable" })) }
                                }
                            }
                        }
                    } }
                }
            }
            section class="ac-card" id="beta-bugs" {
                @if let Some(a) = sel {
                    h2 { "Signaler un bug de la bêta de " (a.nom) }
                    p class="muted small" { "Seules les versions bêta publiées sont proposées." }
                    @if sel_locks.map(|l| l.bugs_beta).unwrap_or(false) { p class="ac-warn" role="status" { "⛔ Les rapports de bug de la bêta sont temporairement désactivés." } }
                    @else { (bug_form(&a.slug, &a.nom, "beta", &sel_versions, profile.windows_version.as_deref().unwrap_or(""), Some(&profile.pc_config), false)) }
                } @else {
                    h2 { "Signaler un bug de la bêta" }
                    p class="muted" { "Choisis d’abord une application dans les filtres ci-dessus : le formulaire de rapport s’adapte ensuite à cette application." }
                }
            }
            @if profile.role == "beta" {
                details class="ac-revoke" {
                    summary { "Révoquer mon titre de bêta-testeur" }
                    p class="muted small" { "Tu perdras l’accès aux versions bêta. Tu pourras postuler à nouveau plus tard." }
                    form action="/actions/revoke-beta" method="post" { button type="submit" class="btn ac-btn-danger" { "Confirmer la révocation" } }
                }
            }
        }
    };
    render(ctx, Page::titled("Zone bêta", body)).await
}

pub async fn appeal(ctx: &Ctx, q: &Q) -> Response {
    let Some(profile) = get_current_profile(ctx).await else { return crate::act::go("/login?next=/appeal", "error", "Connecte-toi pour contester ton bannissement.") };
    if !is_banned(Some(&profile)) { return redirect("/dashboard"); }
    let res = rest(ctx, &format!("/ban_appeals?select=*&user_id=eq.{}&order=created_at.desc&limit=5", profile.id), Opts::default()).await;
    let appeals = res.rows::<serde_json::Value>();
    let has_open = appeals.iter().any(|a| jv(a, "status") == "open");
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Contester mon bannissement" } p class="muted" { (ban_message(&profile)) } } a href="/" class="btn" { "Retour" } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                @if has_open { p class="ac-alert ok" role="status" { "⏳ Ta contestation est en cours d’examen par les administrateurs." } }
                @else {
                    form action="/actions/submit-appeal" method="post" class="ac-form" {
                        p class="muted small" { "Ton message est envoyé uniquement aux administrateurs. Explique pourquoi tu devrais être réintégré." }
                        label class="ac-field" { span { "Ton message" } textarea class="ac-input" name="message" minlength="30" maxlength="3000" required style="min-height:160px" {} }
                        div { button type="submit" class="btn btn-primary" { "Envoyer aux administrateurs" } }
                    }
                }
            }
            @if !appeals.is_empty() {
                section class="ac-card" {
                    h2 { "Mes contestations" }
                    div class="ac-list" { @for a in &appeals {
                        @let st = jv(a, "status");
                        article class="ac-item" {
                            div class="ac-meta" { (pill(if st == "open" { "warn" } else if st == "accepted" { "ok" } else { "err" }, html! { (if st == "open" { "En cours" } else if st == "accepted" { "Acceptée" } else { "Refusée" }) })) span { (crate::format::fmt_date_time_sec(Some(&jv(a, "created_at")))) } }
                            p class="ac-quote" { (jv(a, "message")) }
                        }
                    } }
                }
            }
            form action="/actions/logout" method="post" { button type="submit" class="btn" { "Se déconnecter" } }
        }
    };
    render(ctx, Page::titled("Contester mon bannissement", body)).await
}
