//! /help/[id] et /u/[username]
use super::common::*;
use super::content::{jn, jo, jv};
use crate::act::is_uuid;
use crate::badges::BADGES;
use crate::components::*;
use crate::ctx::Ctx;
use crate::format::{enc, feature_status_label, fmt_date, fmt_date_time, role_label};
use crate::pc::describe_pc;
use crate::sb::{get_current_profile, rest, supabase_fetch, Opts};
use crate::ui::{flash, not_found, render, Page};
use crate::users::{fetch_usernames, get_badges_of, get_public_profile, get_rarity, get_user_stats};
use axum::response::Response;
use maud::{html, Markup};
use serde_json::{json, Value};
use std::collections::HashMap;

fn heart(kind: &str, target_id: &str, post_id: &str, count: i64, mine: bool, can_vote: bool) -> Markup {
    if !can_vote { return html! { span class="ac-heart" { "♥ " (count) } }; }
    html! {
        form action="/actions/toggle-help-heart" method="post" style="display:inline" {
            input type="hidden" name="kind" value=(kind); input type="hidden" name="target_id" value=(target_id); input type="hidden" name="post_id" value=(post_id);
            button type="submit" class=(format!("ac-heart{}", if mine { " on" } else { "" })) aria-pressed=(if mine { "true" } else { "false" }) aria-label=(if mine { "Retirer mon cœur" } else { "Mettre un cœur" }) { "♥ " (count) }
        }
    }
}

pub async fn help_thread(ctx: &Ctx, id: &str, q: &Q) -> Response {
    if !is_uuid(id) { return not_found(ctx).await; }
    let (me, post_res, comments_res) = tokio::join!(get_current_profile(ctx), rest(ctx, &format!("/help_posts?select=*&id=eq.{id}"), Opts::anon()), rest(ctx, &format!("/help_comments?select=*&post_id=eq.{id}&order=created_at.asc"), Opts::anon()));
    let Some(post) = post_res.rows::<Value>().into_iter().next() else { return not_found(ctx).await };
    let comments = comments_res.rows::<Value>();
    let pid = jv(&post, "id");
    let mut target_ids = vec![pid.clone()];
    target_ids.extend(comments.iter().map(|c| jv(c, "id")));
    let mut uids: Vec<Option<String>> = vec![jo(&post, "user_id")];
    uids.extend(comments.iter().map(|c| jo(c, "user_id")));
    let (names, hearts) = tokio::join!(fetch_usernames(ctx, &uids), rest(ctx, &format!("/help_hearts?select=user_id,kind,target_id&target_id=in.({})", target_ids.join(",")), Opts::anon()));
    let mut count: HashMap<String, i64> = HashMap::new();
    let mut mine: Vec<String> = vec![];
    for h in hearts.rows::<Value>() { *count.entry(jv(&h, "target_id")).or_insert(0) += 1; if me.as_ref().map(|m| m.id == jv(&h, "user_id")).unwrap_or(false) { mine.push(jv(&h, "target_id")); } }
    let role = me.as_ref().map(|m| m.role.as_str()).unwrap_or("");
    let is_staff = role == "admin" || role == "moderator";
    let owner_id = jv(&post, "user_id");
    let is_owner = me.as_ref().map(|m| m.id == owner_id).unwrap_or(false);
    let open = jv(&post, "status") == "open";
    let back = format!("/help/{pid}");
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    let body = html! {
        div class="ac-wrap page-in" {
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            p { a href="/help" class="ac-underline" { "← Tous les sujets" } }
            section class="panel" {
                div class="ac-meta" {
                    (pill(if open { "warn" } else { "ok" }, html! { (if open { "Ouvert" } else { "Résolu" }) }))
                    (pill("neutral", html! { (scope_label(&jo(&post, "app").unwrap_or_default())) }))
                    (user_link(names.get(&owner_id).map(|s| s.as_str()), ""))
                    span { (fmt_date_time(Some(&jv(&post, "created_at")))) }
                    (heart("post", &pid, &pid, count.get(&pid).copied().unwrap_or(0), mine.contains(&pid), me.is_some()))
                }
                h1 style="margin:.4rem 0" { (jv(&post, "title")) }
                p style="white-space:pre-wrap" { (jv(&post, "description")) }
                div class="ac-actions" {
                    @if me.is_some() && !is_owner { (report_form("help_post", &pid, &back, false, "Signaler ce sujet")) }
                    @if is_staff {
                        form action="/actions/set-help-status" method="post" { (hid("post_id", &pid)) (hid("status", if open { "resolved" } else { "open" })) (hid("return_to", &back)) button type="submit" class="btn" { (if open { "Marquer comme résolu" } else { "Rouvrir le sujet" }) } }
                    }
                    @if is_staff || is_owner {
                        details class="ac-revoke" { summary { "Supprimer le sujet" } form action="/actions/delete-help-post" method="post" { (hid("post_id", &pid)) (hid("return_to", "/help")) button type="submit" class="btn ac-btn-danger" { "Confirmer la suppression" } } }
                    }
                }
            }
            section {
                h2 class="sec-title" { "Réponses (" (comments.len()) ")" }
                div class="ac-list" {
                    @for c in &comments {
                        @let cid = jv(c, "id");
                        @let sol = c.get("is_solution").and_then(|v| v.as_bool()).unwrap_or(false);
                        @let cuser = jv(c, "user_id");
                        article id=(format!("c-{cid}")) class=(format!("ac-item{}", if sol { " solution" } else { "" })) {
                            div class="ac-meta" {
                                @if sol { (pill("ok", html! { "✅ Solution" })) }
                                (user_link(names.get(&cuser).map(|s| s.as_str()), ""))
                                span { (fmt_date_time(Some(&jv(c, "created_at")))) }
                                (heart("comment", &cid, &pid, count.get(&cid).copied().unwrap_or(0), mine.contains(&cid), me.is_some()))
                            }
                            p style="white-space:pre-wrap;margin:0" { (jv(c, "body")) }
                            div class="ac-actions" {
                                @if is_owner && open { form action="/actions/mark-solution" method="post" { (hid("post_id", &pid)) (hid("comment_id", &cid)) button type="submit" class="btn btn-primary" { "C’est la solution" } } }
                                @if let Some(m) = &me { @if cuser != m.id { (report_form("help_comment", &cid, &back, false, "Signaler")) } }
                                @if is_staff || me.as_ref().map(|m| m.id == cuser).unwrap_or(false) { form action="/actions/delete-help-comment" method="post" { (hid("post_id", &pid)) (hid("comment_id", &cid)) button type="submit" class="btn ac-btn-danger" { "Supprimer" } } }
                            }
                        }
                    }
                    @if comments.is_empty() { p class="muted" { "Aucune réponse pour l’instant." } }
                }
            }
            section class="ac-card" {
                @if !open { p class="muted" { "Ce sujet est résolu et fermé : il n’accepte plus de réponses." } }
                @else if me.is_some() {
                    form action="/actions/add-help-comment" method="post" class="ac-form" {
                        (hid("post_id", &pid))
                        label class="ac-field" { span { "Ta réponse" } textarea class="ac-input" name="body" minlength="2" maxlength="3000" required {} }
                        div { button type="submit" class="btn btn-primary" { "Répondre" } }
                    }
                } @else { p class="muted" { a href=(format!("/login?next={}", enc(&back))) { "Connecte-toi" } " pour répondre." } }
            }
        }
    };
    render(ctx, Page::titled("Forum d’aide", body)).await
}

pub async fn public_profile(ctx: &Ctx, username: &str, q: &Q) -> Response {
    let Some(target) = get_public_profile(ctx, username).await else { return not_found(ctx).await };
    let me = get_current_profile(ctx).await;
    let is_me = me.as_ref().map(|m| m.id == target.id).unwrap_or(false);
    let tid = target.id.clone();
    let (stats, posted_news, posted_ideas) = tokio::join!(
        get_user_stats(ctx, &tid),
        rest(ctx, &format!("/news?select=id,title,slug,published_at&author_id=eq.{tid}&is_published=eq.true&order=published_at.desc&limit=10"), Opts::anon()),
        rest(ctx, &format!("/feature_requests?select=id,title,status,votes_count&user_id=eq.{tid}&order=created_at.desc&limit=20"), Opts::anon()));
    let link_f = async { match &me { Some(m) if !is_me => Some(rest(ctx, &format!("/friendships?select=*&or=(and(requester.eq.{},addressee.eq.{tid}),and(requester.eq.{tid},addressee.eq.{}))", m.id, m.id), Opts::default()).await), _ => None } };
    let (rarity, unlocked, hearts, votes, friends, link) = tokio::join!(
        get_rarity(ctx), get_badges_of(ctx, &tid),
        rest(ctx, &format!("/news_hearts?select=news_id&user_id=eq.{tid}"), Opts::anon()),
        rest(ctx, &format!("/feature_votes?select=feature_id,value&user_id=eq.{tid}"), Opts::anon()),
        supabase_fetch(ctx, "/rest/v1/rpc/visible_friends", Opts::post(json!({ "target": tid }))),
        link_f);
    let news_ids: Vec<String> = hearts.rows::<Value>().iter().map(|h| jv(h, "news_id")).collect();
    let votes_v = votes.rows::<Value>();
    let idea_ids: Vec<String> = votes_v.iter().map(|v| jv(v, "feature_id")).collect();
    let news_f = async { if news_ids.is_empty() { None } else { Some(rest(ctx, &format!("/news?select=id,title,slug&id=in.({})", news_ids.join(",")), Opts::anon()).await) } };
    let ideas_f = async { if idea_ids.is_empty() { None } else { Some(rest(ctx, &format!("/feature_requests?select=id,title&id=in.({})", idea_ids.join(",")), Opts::anon()).await) } };
    let (news_res, ideas_res) = tokio::join!(news_f, ideas_f);
    let news_map: HashMap<String, Value> = news_res.map(|r| r.rows::<Value>().into_iter().map(|n| (jv(&n, "id"), n)).collect()).unwrap_or_default();
    let idea_map: HashMap<String, String> = ideas_res.map(|r| r.rows::<Value>().iter().map(|i| (jv(i, "id"), jv(i, "title"))).collect()).unwrap_or_default();
    let rel = link.and_then(|l| l.rows::<Value>().into_iter().next());
    let pc_rows = describe_pc(target.pc_config.as_ref());
    let friend_list = friends.rows::<Value>();
    let ni = posted_news.rows::<Value>();
    let ii = posted_ideas.rows::<Value>();
    let tname = target.username.clone().unwrap_or_default();
    let back = format!("/u/{}", enc(&tname));
    let bt = target.badge_title.clone().filter(|b| !b.is_empty());
    let hid = |n: &str, v: &str| html! { input type="hidden" name=(n) value=(v); };
    let body = html! {
        div class="ac-wrap page-in" {
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            @if target.is_banned { p class="ac-alert err" role="alert" { "Ce compte est actuellement suspendu." } }
            section class="panel" {
                div class="ac-head" {
                    div class="grow" {
                        h1 { (tname) }
                        div class="ac-badges" {
                            (pill(role_tone(&target.role), html! { (role_label(&target.role)) }))
                            (badge_pill(bt.as_deref(), bt.as_ref().and_then(|b| rarity.get(b).copied()), true))
                            span class="muted small" { "Inscrit le " (fmt_date(Some(&target.created_at))) }
                        }
                        @if let Some(b) = target.bio.as_deref().filter(|b| !b.is_empty()) { p class="ac-bio" { (b) } } @else { p class="muted small" { "Aucune bio." } }
                    }
                    div class="ac-actions" {
                        @if is_me { a class="btn btn-primary" href="/settings" { "Modifier mon profil" } }
                        @if me.as_ref().map(|m| m.role == "admin").unwrap_or(false) { a class="btn btn-primary" href=(format!("/admin?tab=members&user={}", target.id)) { "Gérer le compte" } }
                        @if let Some(m) = &me { @if !is_me {
                            @match &rel {
                                None => { form action="/actions/send-friend-request" method="post" { (hid("target_id", &target.id)) (hid("return_to", &back)) button type="submit" class="btn btn-primary" { "Ajouter en ami" } } }
                                Some(r) => {
                                    @let st = jv(r, "status");
                                    @if st == "pending" && jv(r, "requester") == m.id { span class="ac-pill info" { "Demande envoyée" } }
                                    @if st == "pending" && jv(r, "addressee") == m.id { a class="btn btn-primary" href="/friends" { "Répondre à sa demande" } }
                                    @if st == "accepted" { form action="/actions/remove-friend" method="post" { (hid("id", &jv(r, "id"))) (hid("return_to", &back)) button type="submit" class="btn" { "Retirer des amis" } } }
                                }
                            }
                        } }
                    }
                }
                @if me.is_some() && !is_me { (report_form("profile", &target.id, &back, true, "Signaler ce profil, ce pseudo ou cette bio")) }
                @if me.is_none() { p class="muted small" style="margin-top:.6rem" { a href="/login" { "Connecte-toi" } " pour ajouter en ami ou signaler." } }
            }
            section class="ac-card" { h2 { "Statistiques" } (stats_grid(stats.as_ref(), false)) }
            div class="ac-grid2" {
                section class="ac-card" {
                    h2 { "Configuration" }
                    @if !target.show_config && !is_me { p class="muted" { "Ce membre ne partage pas sa configuration." } } @else {
                        p { b { "Windows :" } " " @if let Some(w) = target.windows_version.as_deref().filter(|w| !w.is_empty()) { (w) } @else { span class="muted" { "non renseigné" } } }
                        @if pc_rows.is_empty() { p class="muted" { "Configuration PC non renseignée." } } @else { ul class="ac-kv" { @for (l, v) in &pc_rows { li { b { (l) } span { (v) } } } } }
                    }
                }
                section class="ac-card" {
                    h2 { "Badges débloqués (" (unlocked.len()) ")" }
                    div class="ac-badges" {
                        @for b in BADGES.iter().filter(|b| unlocked.iter().any(|u| u == b.id)) { (badge_pill(Some(b.id), rarity.get(b.id).copied(), true)) }
                        @if unlocked.is_empty() { span class="muted" { "Aucun badge pour l’instant." } }
                    }
                }
            }
            div class="ac-grid2" {
                section class="ac-card" {
                    h2 { "Cœurs sur des actus (" (news_ids.len()) ")" }
                    @if news_ids.is_empty() { p class="muted" { "Aucun cœur." } } @else { ul class="ac-simple" { @for id in &news_ids { @if let Some(n) = news_map.get(id) { li { "♥ " a href=(format!("/news#{}", jv(n, "slug"))) { (jv(n, "title")) } } } } } }
                }
                section class="ac-card" {
                    h2 { "Votes sur des idées (" (idea_ids.len()) ")" }
                    @if idea_ids.is_empty() { p class="muted" { "Aucun vote." } } @else { ul class="ac-simple" { @for v in &votes_v { @if let Some(t) = idea_map.get(&jv(v, "feature_id")) {
                        li { span class=(if jn(v, "value") == 1 { "vote-up" } else { "vote-down" }) { (if jn(v, "value") == 1 { "▲ Pour" } else { "▼ Contre" }) } " " a href=(format!("/roadmap#idee-{}", jv(v, "feature_id"))) { (t) } }
                    } } } }
                }
            }
            div class="ac-grid2" {
                section class="ac-card" {
                    h2 { "Idées proposées (" (ii.len()) ")" }
                    @if ii.is_empty() { p class="muted" { "Aucune idée proposée." } } @else { ul class="ac-simple" { @for i in &ii {
                        @let vc = jn(i, "votes_count");
                        li { a href=(format!("/roadmap#idee-{}", jv(i, "id"))) { (jv(i, "title")) } " " span class="muted small" { "· " (feature_status_label(&jv(i, "status"))) " · score " (if vc > 0 { format!("+{vc}") } else { vc.to_string() }) } }
                    } } }
                }
                section class="ac-card" {
                    h2 { "Actus publiées (" (ni.len()) ")" }
                    @if ni.is_empty() { p class="muted" { "Aucune actualité publiée." } } @else { ul class="ac-simple" { @for n in &ni { li { a href=(format!("/news#{}", jv(n, "slug"))) { (jv(n, "title")) } " " span class="muted small" { "· " (fmt_date(Some(&jv(n, "published_at")))) } } } } }
                }
            }
            section class="ac-card" {
                h2 { "Amis" }
                @if friend_list.is_empty() {
                    p class="muted" { (if target.friends_visibility == "public" || is_me { "Aucun ami pour l’instant." } else if target.friends_visibility == "friends" { "La liste d’amis est visible uniquement par ses amis (ou vide)." } else { "La liste d’amis est privée (ou vide)." }) }
                } @else { div class="ac-badges" { @for f in &friend_list { (user_link(jo(f, "friend_username").as_deref(), "ac-chip")) } } }
            }
        }
    };
    render(ctx, Page::titled(format!("Profil de {username}"), body)).await
}
