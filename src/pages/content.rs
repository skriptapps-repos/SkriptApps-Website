//! /news, /roadmap, /changelogs, /help, /bug
use super::common::*;
use crate::components::*;
use crate::config::SUPABASE_URL;
use crate::ctx::Ctx;
use crate::format::{bug_status_label, feature_status_label, fmt_date, fmt_date_time, release_type_label, severity_label};
use crate::locks::get_locks;
use crate::sb::{get_current_profile, rest, Auth, Opts};
use crate::ui::{dl_link, flash, render, Page};
use crate::users::fetch_usernames;
use axum::response::Response;
use maud::{html, Markup};
use serde_json::Value;
use std::collections::HashMap;

pub fn jv(v: &Value, k: &str) -> String { v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string() }
pub fn jn(v: &Value, k: &str) -> i64 { v.get(k).and_then(|x| x.as_i64()).unwrap_or(0) }
pub fn jo(v: &Value, k: &str) -> Option<String> { v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from) }

pub fn collapsible(children: Markup) -> Markup {
    html! {
        div data-collapsible data-label="Lire la suite" data-close-label="Réduire" {
            button type="button" class="ac-coll-btn" aria-expanded="false" {
                "Lire la suite"
                svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" { path d="M6 9l6 6 6-6" {} }
            }
            div class="ac-collapse" aria-hidden="true" { div { (children) } }
        }
    }
}

pub async fn news(ctx: &Ctx, q: &Q) -> Response {
    let me = get_current_profile(ctx).await;
    let res = rest(ctx, "/news?is_published=eq.true&order=published_at.desc&limit=100", Opts::default()).await;
    let items = res.rows::<Value>();
    let ids: Vec<String> = items.iter().map(|n| jv(n, "id")).collect();
    let author_ids: Vec<Option<String>> = items.iter().map(|n| jo(n, "author_id")).collect();
    let hearts_fut = async { if ids.is_empty() { None } else { Some(rest(ctx, &format!("/news_hearts?select=user_id,news_id&news_id=in.({})", ids.join(",")), Opts::anon()).await) } };
    let (names, hearts) = tokio::join!(fetch_usernames(ctx, &author_ids), hearts_fut);
    let mut count: HashMap<String, i64> = HashMap::new();
    let mut mine: Vec<String> = vec![];
    if let Some(h) = hearts { for x in h.rows::<Value>() { *count.entry(jv(&x, "news_id")).or_insert(0) += 1; if me.as_ref().map(|m| m.id == jv(&x, "user_id")).unwrap_or(false) { mine.push(jv(&x, "news_id")); } } }
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Actualités" } p class="muted" { "Les dernières nouvelles de Skript Draft." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            @if items.is_empty() { p class="muted" { "Aucune actualité pour l’instant." } } @else {
                div class="ac-list" { @for n in &items {
                    @let id = jv(n, "id");
                    @let on = mine.contains(&id);
                    @let c = count.get(&id).copied().unwrap_or(0);
                    article id=(jv(n, "slug")) class="ac-item hover" {
                        div class="ac-meta" {
                            span { (fmt_date(Some(&jv(n, "published_at")))) }
                            @if let Some(a) = jo(n, "author_id") { span { "par " (user_link(names.get(&a).map(|s| s.as_str()), "")) } }
                        }
                        h2 style="margin:0" { (jv(n, "title")) }
                        @if let Some(s) = jo(n, "summary") { p class="lead" { (s) } }
                        @if let Some(c) = jo(n, "content") { (collapsible(text_block(Some(&c)))) }
                        div class="ac-actions" {
                            @if me.is_some() {
                                form action="/actions/toggle-news-heart" method="post" {
                                    input type="hidden" name="news_id" value=(id); input type="hidden" name="slug" value=(jv(n, "slug"));
                                    button type="submit" class=(format!("ac-heart{}", if on { " on" } else { "" })) aria-pressed=(if on { "true" } else { "false" }) aria-label=(if on { "Retirer mon cœur" } else { "Mettre un cœur" }) { "♥ " (c) }
                                }
                            } @else { a href="/login?next=/news" class="ac-heart" aria-label="Se connecter pour mettre un cœur" { "♥ " (c) } }
                        }
                    }
                } }
            }
        }
    };
    render(ctx, Page::titled("Actualités", body)).await
}

pub async fn roadmap(ctx: &Ctx, q: &Q) -> Response {
    let profile = get_current_profile(ctx).await;
    let locks = get_locks(ctx).await;
    let votes_f = async { match &profile { Some(p) => Some(rest(ctx, &format!("/feature_votes?select=feature_id,value&user_id=eq.{}", p.id), Opts::default()).await), None => None } };
    let notes_f = async { match &profile { Some(_) => Some(rest(ctx, "/idea_notes?select=feature_id,note", Opts::default()).await), None => None } };
    let (ideas_res, votes_res, notes_res) = tokio::join!(rest(ctx, "/feature_requests?order=pinned_at.desc.nullslast,votes_count.desc,created_at.desc&limit=200", Opts::anon()), votes_f, notes_f);
    let notes: HashMap<String, String> = notes_res.map(|r| r.rows::<Value>().iter().map(|n| (jv(n, "feature_id"), jv(n, "note"))).collect()).unwrap_or_default();
    let ideas = ideas_res.rows::<Value>();
    let uids: Vec<Option<String>> = ideas.iter().map(|i| jo(i, "user_id")).collect();
    let names = fetch_usernames(ctx, &uids).await;
    let my_vote: HashMap<String, i64> = votes_res.map(|r| r.rows::<Value>().iter().map(|v| (jv(v, "feature_id"), jn(v, "value"))).collect()).unwrap_or_default();
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Boîte à idées & feuille de route" } p class="muted" { "Propose des fonctionnalités, vote pour ou contre. Appuie à nouveau sur ton vote pour le retirer." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                h2 { "Proposer une idée" }
                @if profile.is_some() {
                    form action="/actions/create-feature-request" method="post" class="ac-form" {
                        label class="ac-field" { span { "Titre" } input class="ac-input" name="title" minlength="4" maxlength="120" required; }
                        label class="ac-field" { span { "Description (facultatif)" } textarea class="ac-input" name="description" maxlength="2000" style="min-height:80px" {} }
                        @if locks.ideas { p class="ac-warn" role="status" { "⛔ Les nouvelles idées sont temporairement désactivées (les votes restent possibles)." } }
                        div { button type="submit" class="btn btn-primary" disabled[locks.ideas] { "Proposer" } }
                    }
                } @else { p class="muted" { a href="/login?next=/roadmap" { "Connecte-toi" } " pour proposer une idée ou voter." } }
            }
            section {
                h2 class="sec-title" { "Idées (" (ideas.len()) ")" }
                @if ideas.is_empty() { p class="muted" { "Aucune idée pour l’instant : lance-toi !" } } @else {
                    div class="ac-list" { @for f in &ideas {
                        @let id = jv(f, "id");
                        @let v = my_vote.get(&id).copied().unwrap_or(0);
                        @let status = jv(f, "status");
                        @let vc = jn(f, "votes_count");
                        article id=(format!("idee-{id}")) class="ac-item ac-idea" {
                            div class="ac-votes" {
                                @if profile.is_some() {
                                    form action="/actions/vote-feature" method="post" { (hid("feature_id", &id)) (hid("value", "1")) button type="submit" class=(format!("ac-vote{}", if v == 1 { " on" } else { "" })) aria-pressed=(if v == 1 { "true" } else { "false" }) aria-label="Voter pour" { span aria-hidden="true" { "▲" } b { (jn(f, "votes_up")) } } }
                                    form action="/actions/vote-feature" method="post" { (hid("feature_id", &id)) (hid("value", "-1")) button type="submit" class=(format!("ac-vote down{}", if v == -1 { " on" } else { "" })) aria-pressed=(if v == -1 { "true" } else { "false" }) aria-label="Voter contre" { span aria-hidden="true" { "▼" } b { (jn(f, "votes_down")) } } }
                                } @else {
                                    a href="/login?next=/roadmap" class="ac-vote" aria-label="Se connecter pour voter" { span aria-hidden="true" { "▲" } b { (jn(f, "votes_up")) } }
                                    a href="/login?next=/roadmap" class="ac-vote down" aria-label="Se connecter pour voter" { span aria-hidden="true" { "▼" } b { (jn(f, "votes_down")) } }
                                }
                            }
                            div class="grow" {
                                div class="ac-meta" {
                                    @if jo(f, "pinned_at").is_some() { (pill("violet", html! { "📌 Épinglée" })) }
                                    (pill(feature_tone(&status), html! { (feature_status_label(&status)) }))
                                    span { "Score : " (if vc > 0 { format!("+{vc}") } else { vc.to_string() }) }
                                    span { "par " (user_link(names.get(&jv(f, "user_id")).map(|s| s.as_str()), "")) }
                                    span { (fmt_date(Some(&jv(f, "created_at")))) }
                                }
                                h3 style="margin:0" { (jv(f, "title")) }
                                @if let Some(d) = jo(f, "description") { p class="muted" style="white-space:pre-wrap;margin:0" { (d) } }
                                @if let Some(n) = notes.get(&id).filter(|n| !n.is_empty()) {
                                    p class="ac-note" { b { "📝 Note de l’équipe" (if Some(jv(f, "user_id")) == profile.as_ref().map(|p| p.id.clone()) { " pour toi" } else { " (visible par l’auteur)" }) " :" } "\n" (n) }
                                }
                                @if let Some(p) = &profile { @if jv(f, "user_id") != p.id { (report_form("idea", &id, &format!("/roadmap#idee-{id}"), false, "Signaler cette idée")) } }
                            }
                        }
                    } }
                }
            }
        }
    };
    render(ctx, Page::titled("Boîte à idées & feuille de route", body)).await
}

pub async fn changelogs(ctx: &Ctx) -> Response {
    let profile = get_current_profile(ctx).await;
    let locks = get_locks(ctx).await;
    let is_beta = profile.as_ref().map(|p| p.role == "beta" || p.role == "admin").unwrap_or(false);
    let beta_f = async { if is_beta { Some(rest(ctx, "/changelogs?channel=eq.beta&is_published=eq.true&order=published_at.desc&limit=100", Opts::default()).await) } else { None } };
    let (stable_res, beta_res) = tokio::join!(rest(ctx, "/changelogs?channel=eq.stable&is_published=eq.true&order=published_at.desc&limit=100", Opts::default()), beta_f);
    let stable = stable_res.rows::<Value>();
    let beta = beta_res.map(|r| r.rows::<Value>()).unwrap_or_default();
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Changelogs" } p class="muted" { "Toutes les versions stables publiées de Skript Draft." } } }
            @if is_beta {
                aside class="ac-card vip" role="note" {
                    h3 { "Zone Bêta-Testeur" }
                    p {
                        @if !beta.is_empty() { (format!("{} version{} bêta disponible{}, la dernière étant la v{}.", beta.len(), if beta.len() > 1 { "s" } else { "" }, if beta.len() > 1 { "s" } else { "" }, jv(&beta[0], "version"))) }
                        @else { "Aucune version bêta publiée pour l’instant." }
                        " " a href="/dashboard#beta" class="ac-underline" { "Ouvrir la zone Bêta-Testeur" }
                    }
                }
            }
            @if stable.is_empty() { p class="muted" { "Aucune version publiée pour l’instant." } } @else {
                div class="ac-list" { @for (i, c) in stable.iter().enumerate() {
                    @let locked = if i == 0 { locks.stable_dl } else { locks.old_dl };
                    article id=(format!("v{}", jv(c, "version"))) class="ac-item" {
                        div class="ac-meta" {
                            (pill(if i == 0 { "violet" } else { "neutral" }, html! { "v" (jv(c, "version")) }))
                            (pill("neutral", html! { (release_type_label(&jv(c, "release_type"))) }))
                            @if i == 0 { (pill("ok", html! { "Dernière version" })) }
                            span { (fmt_date(Some(&jv(c, "published_at")))) }
                        }
                        h3 { (jv(c, "title")) }
                        (text_block(Some(&jv(c, "content"))))
                        @if jo(c, "download_url").is_some() || jo(c, "portable_url").is_some() {
                            div class="ac-actions" {
                                @if let Some(u) = jo(c, "download_url") { (dl_link(&u, locked, if i == 0 { "btn btn-primary" } else { "btn" }, false, html! { "Installateur (setup)" })) }
                                @if let Some(u) = jo(c, "portable_url") { (dl_link(&u, locked, "btn", false, html! { "Version portable" })) }
                            }
                        }
                    }
                } }
            }
        }
    };
    render(ctx, Page::titled("Changelogs", body)).await
}

pub async fn help(ctx: &Ctx, q: &Q) -> Response {
    let profile = get_current_profile(ctx).await;
    let locks = get_locks(ctx).await;
    let res = rest(ctx, "/help_posts?select=*&order=created_at.desc&limit=200", Opts::anon()).await;
    let mut posts = res.rows::<Value>();
    posts.sort_by_key(|p| if jv(p, "status") == "open" { 0 } else { 1 }); // tri stable : sujets ouverts d'abord
    let ids: Vec<String> = posts.iter().map(|p| jv(p, "id")).collect();
    let uids: Vec<Option<String>> = posts.iter().map(|p| jo(p, "user_id")).collect();
    let comments_f = async { if ids.is_empty() { None } else { Some(rest(ctx, &format!("/help_comments?select=post_id&post_id=in.({})", ids.join(",")), Opts::anon()).await) } };
    let (names, comments) = tokio::join!(fetch_usernames(ctx, &uids), comments_f);
    let mut counts: HashMap<String, i64> = HashMap::new();
    if let Some(c) = comments { for x in c.rows::<Value>() { *counts.entry(jv(&x, "post_id")).or_insert(0) += 1; } }
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Forum d’aide" } p class="muted" { "Pose une question, les autres membres et l’équipe te répondent. L’auteur du sujet choisit la réponse qui l’a aidé : le sujet est alors résolu." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                h2 { "Poser une question" }
                @if profile.is_some() {
                    form action="/actions/create-help-post" method="post" class="ac-form" {
                        label class="ac-field" { span { "Sujet" } input class="ac-input" name="title" minlength="4" maxlength="140" required; }
                        label class="ac-field" { span { "Description" } textarea class="ac-input" name="description" minlength="10" maxlength="5000" required {} }
                        @if locks.help { p class="ac-warn" role="status" { "⛔ La création de nouveaux sujets est temporairement désactivée (tu peux toujours répondre aux sujets existants)." } }
                        div { button type="submit" class="btn btn-primary" disabled[locks.help] { "Publier" } }
                    }
                } @else { p class="muted" { a href="/login?next=/help" { "Connecte-toi" } " pour poser une question ou répondre." } }
            }
            section {
                h2 class="sec-title" { "Sujets (" (posts.len()) ")" }
                @if posts.is_empty() { p class="muted" { "Aucun sujet pour l’instant." } } @else {
                    div class="ac-list" { @for p in &posts {
                        @let open = jv(p, "status") == "open";
                        article class="ac-item hover" {
                            div class="ac-meta" {
                                (pill(if open { "warn" } else { "ok" }, html! { (if open { "Ouvert" } else { "Résolu" }) }))
                                (user_link(names.get(&jv(p, "user_id")).map(|s| s.as_str()), ""))
                                span { (fmt_date(Some(&jv(p, "created_at")))) }
                                span { "💬 " (counts.get(&jv(p, "id")).copied().unwrap_or(0)) }
                            }
                            h3 style="margin:0" { a href=(format!("/help/{}", jv(p, "id"))) class="ac-user" { (jv(p, "title")) } }
                        }
                    } }
                }
            }
        }
    };
    render(ctx, Page::titled("Forum d’aide", body)).await
}

pub async fn bug(ctx: &Ctx, q: &Q) -> Response {
    let profile = get_current_profile(ctx).await;
    let locks = get_locks(ctx).await;
    let mine_f = async { match &profile { Some(p) => Some(rest(ctx, &format!("/bug_reports?user_id=eq.{}&order=created_at.desc", p.id), Opts { auth: Auth::Session, ..Default::default() }).await), None => None } };
    let (versions, mine) = tokio::join!(crate::app_data::get_public_versions(ctx), mine_f);
    let bugs = mine.map(|r| r.rows::<Value>()).unwrap_or_default();
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Signaler un bug" } p class="muted" {
                @if profile.is_some() { "Ton rapport sera lié à ton compte : tu pourras suivre son statut ci-dessous." }
                @else { "Tu n’as pas besoin de compte : ton rapport peut être envoyé de façon anonyme. " a href="/login" { "Connecte-toi" } " si tu veux suivre son statut." }
            } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                p class="muted small" { "Seules les versions publiées publiquement sont proposées." }
                @if locks.bugs_stable { p class="ac-warn" role="status" { "⛔ Les rapports de bug sont temporairement désactivés. Réessaie plus tard." } }
                @else { (bug_form("stable", &versions, profile.as_ref().and_then(|p| p.windows_version.as_deref()).unwrap_or(""), profile.as_ref().map(|p| &p.pc_config), profile.is_none())) }
            }
            @if profile.is_some() {
                section class="ac-card" {
                    h2 { "Mes rapports (" (bugs.len()) ")" }
                    @if bugs.is_empty() { p class="muted" { "Tu n’as encore signalé aucun bug." } } @else {
                        div class="ac-list" { @for b in &bugs {
                            @let st = jv(b, "status"); @let sev = jv(b, "severity");
                            article class=(format!("ac-item{}", if sev == "critical" && st != "closed" && st != "resolved" { " hot" } else { "" })) {
                                div class="ac-meta" {
                                    (pill(bug_tone(&st), html! { (bug_status_label(&st)) }))
                                    (pill(severity_tone(&sev), html! { (severity_label(&sev)) }))
                                    @if jv(b, "channel") == "beta" { (pill("violet", html! { "Bêta" })) }
                                    @if let Some(v) = jo(b, "app_version") { span { "v" (v) } }
                                    @if let Some(v) = jo(b, "windows_version") { span { (v) } }
                                    span { (fmt_date_time(Some(&jv(b, "created_at")))) }
                                }
                                h4 { (jv(b, "title")) }
                                p class="ac-quote" { (jv(b, "description")) }
                                @if let Some(sp) = jo(b, "screenshot_path") {
                                    @let url = format!("{}/storage/v1/object/public/bug-screenshots/{}", *SUPABASE_URL, sp);
                                    a href=(url) target="_blank" rel="noopener noreferrer" { img src=(url) alt="Capture d’écran jointe" class="ac-shot-preview" loading="lazy"; }
                                }
                                @if let Some(n) = jo(b, "admin_note") { p class="ac-note" { b { "Réponse de l’équipe :" } "\n" (n) } }
                            }
                        } }
                    }
                }
            }
        }
    };
    render(ctx, Page::titled("Signaler un bug", body)).await
}
