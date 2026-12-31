//! Port de src/app/actions2.ts (cœurs, votes, amis, forum d'aide, signalements)
use crate::act::*;
use crate::actions::{req, s, Fd};
use crate::config::site_url;
use crate::ctx::Ctx;
use crate::email::{email_layout, esc, send_email};
use crate::format::{enc, report_target_label, REPORT_REASONS};
use crate::locks::get_locks;
use crate::privileged::get_staff_emails;
use crate::sb::{rest, supabase_fetch, Opts, Profile};
use axum::extract::{Extension, Form};
use axum::response::Response;
use serde_json::{json, Value};

const TARGETS: [&str; 6] = ["profile", "username", "bio", "idea", "help_post", "help_comment"];
fn minimal() -> Option<String> { Some("return=minimal".into()) }
fn rerr(r: &crate::sb::SbResult) -> String { r.error.clone().unwrap_or_default() }
fn jlen(v: &str) -> usize { v.encode_utf16().count() }
fn del(ctx: &Ctx, path: String) -> impl std::future::Future<Output = crate::sb::SbResult> + '_ { async move { rest(ctx, &path, Opts { method: Some("DELETE"), prefer: minimal(), ..Default::default() }).await } }
fn patch(ctx: &Ctx, path: String, body: Value) -> impl std::future::Future<Output = crate::sb::SbResult> + '_ { async move { rest(ctx, &path, Opts { method: Some("PATCH"), body: Some(body), prefer: minimal(), ..Default::default() }).await } }
fn post<'a>(ctx: &'a Ctx, path: &str, body: Value) -> impl std::future::Future<Output = crate::sb::SbResult> + 'a { let p = path.to_string(); async move { rest(ctx, &p, Opts { method: Some("POST"), body: Some(body), prefer: minimal(), ..Default::default() }).await } }
fn nz(v: String) -> Value { if v.is_empty() { Value::Null } else { Value::String(v) } }
fn first(r: &crate::sb::SbResult) -> Option<Value> { r.rows::<Value>().into_iter().next() }
fn vs(v: &Value, k: &str) -> Option<String> { v.get(k).and_then(|x| x.as_str()).map(String::from) }

pub async fn toggle_news_heart(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let news_id = s(&fd, "news_id", 50);
    let slug = s(&fd, "slug", 100);
    if !is_uuid(&news_id) { return go("/news", "error", "Requête invalide."); }
    let existing = rest(&ctx, &format!("/news_hearts?select=news_id&user_id=eq.{}&news_id=eq.{news_id}", profile.id), Opts::default()).await;
    let res = if existing.ok && !existing.rows::<Value>().is_empty() { del(&ctx, format!("/news_hearts?user_id=eq.{}&news_id=eq.{news_id}", profile.id)).await } else { post(&ctx, "/news_hearts", json!({ "user_id": profile.id, "news_id": news_id })).await };
    if !res.ok { return go("/news", "error", &format!("Impossible : {}", rerr(&res))); }
    redirect(&format!("/news{}", if slug.is_empty() { String::new() } else { format!("#{}", enc(&slug)) }))
}

pub async fn vote_feature(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let feature_id = s(&fd, "feature_id", 50);
    let value: i64 = if s(&fd, "value", 3) == "-1" { -1 } else { 1 };
    if !is_uuid(&feature_id) { return go("/roadmap", "error", "Requête invalide."); }
    let idea = rest(&ctx, &format!("/feature_requests?select=status&id=eq.{feature_id}"), Opts::default()).await;
    let Some(status) = first(&idea).and_then(|r| r.get("status").and_then(|v| v.as_str()).map(String::from)) else { return go("/roadmap", "error", "Idée introuvable.") };
    if crate::format::idea_closed(&status) { return go("/roadmap", "error", "Cette idée est fermée : les votes sont clos."); }
    let existing = rest(&ctx, &format!("/feature_votes?select=value&user_id=eq.{}&feature_id=eq.{feature_id}", profile.id), Opts::default()).await;
    let current = first(&existing).and_then(|r| r.get("value").and_then(|v| v.as_i64()));
    let q = format!("/feature_votes?user_id=eq.{}&feature_id=eq.{feature_id}", profile.id);
    let res = match current {
        Some(c) if c == value => del(&ctx, q).await,
        Some(_) => patch(&ctx, q, json!({ "value": value })).await,
        None => post(&ctx, "/feature_votes", json!({ "user_id": profile.id, "feature_id": feature_id, "value": value })).await,
    };
    if !res.ok { return go("/roadmap", "error", &format!("Vote impossible : {}", rerr(&res))); }
    redirect(&format!("/roadmap#idee-{feature_id}"))
}

// ---------------------------------------------------------------- Amis
async fn create_friend_request(ctx: &Ctx, me: &Profile, target_id: &str, back: &str) -> Response {
    if target_id == me.id { return go(back, "error", "Tu ne peux pas t’ajouter toi-même."); }
    let exist = rest(ctx, &format!("/friendships?select=id,status&or=(and(requester.eq.{},addressee.eq.{target_id}),and(requester.eq.{target_id},addressee.eq.{}))", me.id, me.id), Opts::default()).await;
    if let Some(row) = first(&exist) { return go(back, "error", if vs(&row, "status").as_deref() == Some("accepted") { "Vous êtes déjà amis." } else { "Une demande est déjà en attente." }); }
    let res = post(ctx, "/friendships", json!({ "requester": me.id, "addressee": target_id })).await;
    if !res.ok { return go(back, "error", &format!("Demande impossible : {}", rerr(&res))); }
    go(back, "ok", "Demande d’ami envoyée.")
}

pub async fn send_friend_request(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let me = req!(require_profile(&ctx));
    let target_id = s(&fd, "target_id", 50);
    let back = safe_path(&s(&fd, "return_to", 200), "/friends");
    if !is_uuid(&target_id) { return go(&back, "error", "Requête invalide."); }
    create_friend_request(&ctx, &me, &target_id, &back).await
}

pub async fn send_friend_request_by_name(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let me = req!(require_profile(&ctx));
    let name = s(&fd, "username", 24);
    if name.is_empty() { return go("/friends", "error", "Saisis un pseudo."); }
    let r = supabase_fetch(&ctx, "/rest/v1/rpc/public_profile", Opts::post_anon(json!({ "name": name }))).await;
    let Some(target) = first(&r).and_then(|t| vs(&t, "id")) else { return go("/friends", "error", "Aucun membre avec ce pseudo.") };
    create_friend_request(&ctx, &me, &target, "/friends").await
}

pub async fn respond_friend_request(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_profile(&ctx));
    let id = s(&fd, "id", 50);
    let decision = s(&fd, "decision", 10);
    if !is_uuid(&id) || (decision != "accept" && decision != "decline") { return go("/friends", "error", "Requête invalide."); }
    let res = if decision == "accept" { patch(&ctx, format!("/friendships?id=eq.{id}"), json!({ "status": "accepted" })).await } else { del(&ctx, format!("/friendships?id=eq.{id}")).await };
    if !res.ok { return go("/friends", "error", &format!("Impossible : {}", rerr(&res))); }
    go("/friends", "ok", if decision == "accept" { "Ami ajouté." } else { "Demande refusée." })
}

pub async fn remove_friend(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_profile(&ctx));
    let id = s(&fd, "id", 50);
    let back = safe_path(&s(&fd, "return_to", 200), "/friends");
    if !is_uuid(&id) { return go(&back, "error", "Requête invalide."); }
    let res = del(&ctx, format!("/friendships?id=eq.{id}")).await;
    if !res.ok { return go(&back, "error", &format!("Impossible : {}", rerr(&res))); }
    go(&back, "ok", "Lien d’amitié supprimé.")
}

// ---------------------------------------------------------------- Forum d'aide
pub async fn create_help_post(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    if get_locks(&ctx).await.help { return go("/help", "error", "La création de nouveaux sujets est temporairement désactivée."); }
    let title = s(&fd, "title", 140);
    let description = s(&fd, "description", 5000);
    let scope = { let a = s(&fd, "app", 60); if crate::data::valid_scope(&a) { a } else { "general".to_string() } };
    if jlen(&title) < 4 { return go("/help", "error", "Donne un sujet à ta question (4 caractères minimum)."); }
    if jlen(&description) < 10 { return go("/help", "error", "Décris ton problème en au moins 10 caractères."); }
    let res = rest(&ctx, "/help_posts", Opts::post(json!({ "user_id": profile.id, "title": title, "description": description, "app": scope }))).await;
    let id = first(&res).and_then(|r| vs(&r, "id")).filter(|i| !i.is_empty());
    match (res.ok, id) { (true, Some(id)) => redirect(&format!("/help/{id}")), _ => go("/help", "error", &format!("Publication impossible : {}", rerr(&res))) }
}

pub async fn add_help_comment(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let post_id = s(&fd, "post_id", 50);
    let body = s(&fd, "body", 3000);
    if !is_uuid(&post_id) { return go("/help", "error", "Requête invalide."); }
    if jlen(&body) < 2 { return go(&format!("/help/{post_id}"), "error", "Écris une réponse."); }
    let post_r = rest(&ctx, &format!("/help_posts?select=status&id=eq.{post_id}"), Opts::default()).await;
    if first(&post_r).and_then(|p| vs(&p, "status")).as_deref() != Some("open") { return go(&format!("/help/{post_id}"), "error", "Ce sujet est fermé."); }
    let res = post(&ctx, "/help_comments", json!({ "post_id": post_id, "user_id": profile.id, "body": body })).await;
    if !res.ok { return go(&format!("/help/{post_id}"), "error", &format!("Envoi impossible : {}", rerr(&res))); }
    go(&format!("/help/{post_id}"), "ok", "Réponse publiée.")
}

pub async fn mark_solution(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let post_id = s(&fd, "post_id", 50);
    let comment_id = s(&fd, "comment_id", 50);
    if !is_uuid(&post_id) || !is_uuid(&comment_id) { return go("/help", "error", "Requête invalide."); }
    let post_r = rest(&ctx, &format!("/help_posts?select=user_id&id=eq.{post_id}"), Opts::default()).await;
    if first(&post_r).and_then(|p| vs(&p, "user_id")).as_deref() != Some(profile.id.as_str()) { return go(&format!("/help/{post_id}"), "error", "Seul l’auteur du sujet peut choisir la solution."); }
    patch(&ctx, format!("/help_comments?post_id=eq.{post_id}&is_solution=eq.true"), json!({ "is_solution": false })).await;
    let mark = patch(&ctx, format!("/help_comments?id=eq.{comment_id}&post_id=eq.{post_id}"), json!({ "is_solution": true })).await;
    if !mark.ok { return go(&format!("/help/{post_id}"), "error", &format!("Impossible : {}", rerr(&mark))); }
    patch(&ctx, format!("/help_posts?id=eq.{post_id}"), json!({ "status": "resolved" })).await;
    go(&format!("/help/{post_id}"), "ok", "Solution enregistrée : le sujet est résolu.")
}

pub async fn set_help_status(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let post_id = s(&fd, "post_id", 50);
    let status = one_of(&["open", "resolved"], &s(&fd, "status", 10));
    let back = safe_path(&s(&fd, "return_to", 200), &format!("/help/{post_id}"));
    let (true, Some(status)) = (is_uuid(&post_id), status) else { return go("/help", "error", "Requête invalide.") };
    let res = patch(&ctx, format!("/help_posts?id=eq.{post_id}"), json!({ "status": status })).await;
    if !res.ok { return go(&back, "error", &format!("Impossible : {}", rerr(&res))); }
    go(&back, "ok", if status == "resolved" { "Sujet marqué comme résolu." } else { "Sujet rouvert." })
}

pub async fn delete_help_post(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_profile(&ctx));
    let post_id = s(&fd, "post_id", 50);
    let back = safe_path(&s(&fd, "return_to", 200), "/help");
    if !is_uuid(&post_id) { return go("/help", "error", "Requête invalide."); }
    let res = del(&ctx, format!("/help_posts?id=eq.{post_id}")).await;
    if !res.ok { return go(&back, "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go(if back == format!("/help/{post_id}") { "/help" } else { &back }, "ok", "Sujet supprimé définitivement.")
}

pub async fn delete_help_comment(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_profile(&ctx));
    let post_id = s(&fd, "post_id", 50);
    let comment_id = s(&fd, "comment_id", 50);
    if !is_uuid(&post_id) || !is_uuid(&comment_id) { return go("/help", "error", "Requête invalide."); }
    let res = del(&ctx, format!("/help_comments?id=eq.{comment_id}")).await;
    if !res.ok { return go(&format!("/help/{post_id}"), "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go(&format!("/help/{post_id}"), "ok", "Commentaire supprimé.")
}

pub async fn toggle_help_heart(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let kind = one_of(&["post", "comment"], &s(&fd, "kind", 10));
    let target_id = s(&fd, "target_id", 50);
    let post_id = s(&fd, "post_id", 50);
    let (Some(kind), true, true) = (kind, is_uuid(&target_id), is_uuid(&post_id)) else { return go("/help", "error", "Requête invalide.") };
    let existing = rest(&ctx, &format!("/help_hearts?select=target_id&user_id=eq.{}&kind=eq.{kind}&target_id=eq.{target_id}", profile.id), Opts::default()).await;
    let res = if existing.ok && !existing.rows::<Value>().is_empty() { del(&ctx, format!("/help_hearts?user_id=eq.{}&kind=eq.{kind}&target_id=eq.{target_id}", profile.id)).await } else { post(&ctx, "/help_hearts", json!({ "user_id": profile.id, "kind": kind, "target_id": target_id })).await };
    if !res.ok { return go(&format!("/help/{post_id}"), "error", &format!("Impossible : {}", rerr(&res))); }
    redirect(&format!("/help/{post_id}"))
}

// ---------------------------------------------------------------- Signalements
pub async fn submit_report(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let me = req!(require_profile(&ctx));
    let reasons: Vec<&str> = REPORT_REASONS.iter().map(|r| r.0).collect();
    let target_type = one_of(&TARGETS, &s(&fd, "target_type", 20));
    let target_id = s(&fd, "target_id", 50);
    let reason = one_of(&reasons, &s(&fd, "reason", 20));
    let details = s(&fd, "details", 1000);
    let back = safe_path(&s(&fd, "return_to", 200), "/dashboard");
    let (Some(target_type), true) = (target_type, is_uuid(&target_id)) else { return go(&back, "error", "Requête invalide.") };
    let Some(reason) = reason else { return go(&back, "error", "Choisis un motif de signalement.") };
    if reason == "other" && jlen(&details) < 5 { return go(&back, "error", "Pour le motif « Autre », la description est obligatoire."); }

    let target_user: Option<String>;
    let snapshot: String;
    if matches!(target_type, "profile" | "username" | "bio") {
        let r = supabase_fetch(&ctx, "/rest/v1/rpc/public_profile_by_id", Opts::post_anon(json!({ "uid": target_id }))).await;
        let Some(p) = first(&r) else { return go(&back, "error", "Profil introuvable.") };
        target_user = vs(&p, "id");
        snapshot = if target_type == "bio" { vs(&p, "bio").unwrap_or_else(|| "(bio vide)".into()) } else { vs(&p, "username").unwrap_or_default() };
    } else if target_type == "idea" {
        let r = rest(&ctx, &format!("/feature_requests?select=user_id,title,description&id=eq.{target_id}"), Opts::default()).await;
        let Some(x) = first(&r) else { return go(&back, "error", "Idée introuvable.") };
        target_user = vs(&x, "user_id");
        snapshot = format!("{}\n{}", vs(&x, "title").unwrap_or_default(), vs(&x, "description").unwrap_or_default()).trim().to_string();
    } else if target_type == "help_post" {
        let r = rest(&ctx, &format!("/help_posts?select=user_id,title,description&id=eq.{target_id}"), Opts::default()).await;
        let Some(x) = first(&r) else { return go(&back, "error", "Sujet introuvable.") };
        target_user = vs(&x, "user_id");
        snapshot = format!("{}\n{}", vs(&x, "title").unwrap_or_default(), vs(&x, "description").unwrap_or_default());
    } else {
        let r = rest(&ctx, &format!("/help_comments?select=user_id,body&id=eq.{target_id}"), Opts::default()).await;
        let Some(x) = first(&r) else { return go(&back, "error", "Commentaire introuvable.") };
        target_user = vs(&x, "user_id");
        snapshot = vs(&x, "body").unwrap_or_default();
    }
    if target_user.as_deref() == Some(me.id.as_str()) { return go(&back, "error", "Tu ne peux pas signaler ton propre contenu."); }
    let dup = rest(&ctx, &format!("/reports?select=id&reporter_id=eq.{}&target_type=eq.{target_type}&target_id=eq.{target_id}&status=eq.open", me.id), Opts::default()).await;
    if dup.ok && !dup.rows::<Value>().is_empty() { return go(&back, "error", "Tu as déjà signalé ce contenu : il est en cours d’examen."); }
    let snap1500: String = snapshot.chars().take(1500).collect();
    let res = post(&ctx, "/reports", json!({ "reporter_id": me.id, "target_type": target_type, "target_id": target_id, "target_user_id": target_user, "reason": reason, "details": nz(details.clone()), "snapshot": snap1500 })).await;
    if !res.ok { return go(&back, "error", &format!("Signalement impossible : {}", rerr(&res))); }
    let label = report_target_label(target_type);
    let reason_label = REPORT_REASONS.iter().find(|r| r.0 == reason).map(|r| r.1).unwrap_or(reason);
    let snap800: String = snapshot.chars().take(800).collect();
    let html = email_layout(&format!("Nouveau signalement : {label}"), &format!(
        "<p><b>Signalé par :</b> {}<br><b>Motif :</b> {}</p>\n     {}\n     <p><b>Contenu signalé :</b></p>\n     <blockquote style=\"margin:0;padding:12px 16px;background:#fef2f2;border-left:4px solid #dc2626;border-radius:6px;white-space:pre-wrap\">{}</blockquote>\n     <p><a href=\"{}/admin?tab=reports\" style=\"color:#7c3aed\">Ouvrir les signalements</a></p>",
        esc(me.username.as_deref().unwrap_or("")), esc(reason_label), if details.is_empty() { String::new() } else { format!("<p><b>Description :</b> {}</p>", esc(&details)) }, esc(&snap800), esc(&site_url())));
    for to in get_staff_emails(&ctx).await { send_email(&to, &format!("Signalement : {label} ({reason_label})"), &html, None).await; }
    go(&back, "ok", "Signalement envoyé à l’équipe de modération. Merci !")
}

pub async fn update_report(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let staff = req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    let status = one_of(&["dismissed", "actioned", "open"], &s(&fd, "status", 10));
    let (true, Some(status)) = (is_uuid(&id), status) else { return go("/admin?tab=reports", "error", "Requête invalide.") };
    let res = patch(&ctx, format!("/reports?id=eq.{id}"), json!({ "status": status, "handled_by": staff.id })).await;
    if !res.ok { return go("/admin?tab=reports", "error", &format!("Impossible : {}", rerr(&res))); }
    go("/admin?tab=reports", "ok", "Signalement mis à jour.")
}

pub async fn delete_reported_content(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let staff = req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=reports", "error", "Requête invalide."); }
    let r = rest(&ctx, &format!("/reports?select=target_type,target_id&id=eq.{id}"), Opts::default()).await;
    let Some(rep) = first(&r) else { return go("/admin?tab=reports", "error", "Signalement introuvable.") };
    let table = match vs(&rep, "target_type").as_deref() { Some("idea") => Some("feature_requests"), Some("help_post") => Some("help_posts"), Some("help_comment") => Some("help_comments"), _ => None };
    let Some(table) = table else { return go("/admin?tab=reports", "error", "Ce type de contenu ne se supprime pas ici : utilise la gestion du membre.") };
    let d = del(&ctx, format!("/{table}?id=eq.{}", vs(&rep, "target_id").unwrap_or_default())).await;
    if !d.ok { return go("/admin?tab=reports", "error", &format!("Suppression impossible : {}", rerr(&d))); }
    patch(&ctx, format!("/reports?id=eq.{id}"), json!({ "status": "actioned", "handled_by": staff.id })).await;
    go("/admin?tab=reports", "ok", "Contenu supprimé et signalement traité.")
}
