use crate::act::*;
use crate::app_data::{get_beta_versions, get_public_versions};
use crate::badges::{badge_by_id, BADGES};
use crate::config::site_url;
use crate::ctx::Ctx;
use crate::email::{email_layout, esc, send_batch_email, send_email};
use crate::format::{beta_retry_date, fmt_date, BAN_REASONS};
use crate::locks::{get_app_locks, get_locks, LOCK_DEFS};
use crate::password::validate_password;
use crate::pc::{pc_one_line, read_pc_config};
use crate::privileged::{get_admin_emails, get_staff_emails};
use crate::sb::{get_session, rest, supabase_fetch, Auth, Opts, Profile};
use crate::users::get_badges_of;
use axum::extract::{Extension, Form};
use axum::response::Response;
use chrono::{Datelike, Duration, TimeZone, Timelike, Utc};
use serde_json::{json, Value};
use std::collections::HashMap;

pub type Fd = HashMap<String, String>;
pub fn raw(fd: &Fd, k: &str) -> String { fd.get(k).cloned().unwrap_or_default() }
pub fn on(fd: &Fd, k: &str) -> bool { fd.get(k).map(|v| v == "on").unwrap_or(false) }
pub fn s(fd: &Fd, k: &str, max: usize) -> String { str_field(fd, k, max) }

macro_rules! req { ($e:expr) => { match $e.await { Ok(p) => p, Err(r) => return r } }; }
pub(crate) use req;

pub(crate) fn fr_auth_error(message: Option<&str>) -> String {
    let m = message.unwrap_or("").to_lowercase();
    let c = |x: &str| m.contains(x);
    if c("invalid login") { "E-mail ou mot de passe incorrect.".into() }
    else if c("not confirmed") { "Confirme d’abord ton adresse e-mail (lien reçu par mail).".into() }
    else if c("already registered") || c("already been registered") { "Un compte existe déjà avec cette adresse e-mail.".into() }
    else if c("password") && c("characters") { "Le mot de passe est trop court.".into() }
    else if c("rate limit") || c("too many") { "Trop de tentatives. Réessaie dans quelques minutes.".into() }
    else if c("valid email") || c("invalid email") { "Adresse e-mail invalide.".into() }
    else if c("different from the old") { "Le nouveau mot de passe doit être différent de l’ancien.".into() }
    else if c("weak") || c("pwned") || c("easy to guess") { "Ce mot de passe est trop faible. Choisis-en un plus long et moins courant.".into() }
    else if c("session") && c("missing") { "Session expirée. Reconnecte-toi.".into() }
    else if c("database error") { "Création impossible (pseudo déjà pris ?). Réessaie avec un autre pseudo.".into() }
    else { match message.filter(|m| !m.is_empty()) { Some(m) => format!("Erreur : {m}"), None => "Une erreur est survenue. Réessaie.".into() } }
}

pub const ROLES: [&str; 4] = ["user", "beta", "moderator", "admin"];
pub const RELEASE_TYPES: [&str; 5] = ["major", "minor", "patch", "hotfix", "beta"];
pub const CHANNELS: [&str; 2] = ["stable", "beta"];
pub const SEVERITIES: [&str; 3] = ["low", "normal", "critical"];
pub const BUG_STATUSES: [&str; 4] = ["open", "in_progress", "resolved", "closed"];
pub const FEATURE_STATUSES: [&str; 5] = ["under_review", "planned", "in_progress", "completed", "declined"];
pub const VISIBILITIES: [&str; 3] = ["public", "friends", "private"];

pub(crate) async fn username_taken(ctx: &Ctx, name: &str) -> bool {
    let r = supabase_fetch(ctx, "/rest/v1/rpc/username_taken", Opts::post_anon(json!({ "name": name }))).await;
    r.ok && r.data == Some(Value::Bool(true))
}
pub(crate) fn jstr<'a>(v: &'a Value, k: &str) -> Option<&'a str> { v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()) }
fn start_session(ctx: &Ctx, d: &Value) { ctx.set_session(jstr(d, "access_token").unwrap_or(""), jstr(d, "refresh_token").unwrap_or(""), d.get("expires_in").and_then(|v| v.as_i64()).unwrap_or(3600)); }

pub async fn login(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let email = s(&fd, "email", 254).to_lowercase();
    let password = raw(&fd, "password");
    let next = safe_path(&s(&fd, "next", 200), "/dashboard");
    if email.is_empty() || password.is_empty() { return go("/login", "error", "Renseigne ton e-mail et ton mot de passe."); }
    let res = supabase_fetch(&ctx, "/auth/v1/token?grant_type=password", Opts::post_anon(json!({ "email": email, "password": password }))).await;
    let session = res.data.clone().filter(|d| res.ok && jstr(d, "access_token").is_some());
    let Some(session) = session else { return go("/login", "error", &fr_auth_error(res.error.as_deref())) };
    if get_locks(&ctx).await.login {
        let uid = session.get("user").and_then(|u| jstr(u, "id")).map(String::from);
        let role = match uid {
            Some(id) => rest(&ctx, &format!("/profiles?id=eq.{id}&select=role"), Opts { auth: Auth::Token(jstr(&session, "access_token").map(String::from)), ..Default::default() }).await.rows::<Value>().first().and_then(|r| jstr(r, "role").map(String::from)),
            None => None,
        };
        if role.as_deref() != Some("admin") { return go("/login", "error", "La connexion est temporairement désactivée (réservée aux administrateurs)."); }
    }
    start_session(&ctx, &session);
    redirect(&next)
}

pub async fn signup(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let email = s(&fd, "email", 254).to_lowercase();
    let username = s(&fd, "username", 24);
    let password = raw(&fd, "password");
    let back = "/login?mode=signup";
    if get_locks(&ctx).await.signup { return go(back, "error", "Les inscriptions sont temporairement fermées."); }
    if !email_ok(&email) { return go(back, "error", "Adresse e-mail invalide."); }
    if !username_ok(&username) { return go(back, "error", USERNAME_MSG); }
    if let Some(e) = validate_password(&password) { return go(back, "error", &e); }
    if username_taken(&ctx, &username).await { return go(back, "error", "Ce pseudo est déjà pris. Choisis-en un autre."); }
    let res = supabase_fetch(&ctx, "/auth/v1/signup", Opts::post_anon(json!({ "email": email, "password": password, "data": { "username": username } }))).await;
    if !res.ok { return go(back, "error", &fr_auth_error(res.error.as_deref())); }
    if let Some(d) = &res.data { if jstr(d, "access_token").is_some() && jstr(d, "refresh_token").is_some() { start_session(&ctx, d); return redirect("/dashboard"); } }
    go("/login", "ok", "Compte créé ! Vérifie ta boîte mail et clique sur le lien de confirmation, puis connecte-toi.")
}

pub async fn request_password_reset(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let email = s(&fd, "email", 254).to_lowercase();
    if !email_ok(&email) { return go("/forgot-password", "error", "Adresse e-mail invalide."); }
    let redirect_to = crate::format::enc(&format!("{}/reset-password", site_url()));
    let res = supabase_fetch(&ctx, &format!("/auth/v1/recover?redirect_to={redirect_to}"), Opts::post_anon(json!({ "email": email }))).await;
    if res.status == 429 { return go("/forgot-password", "error", "Trop de demandes. Réessaie dans quelques minutes."); }
    go("/forgot-password", "ok", "Si un compte existe pour cette adresse, un e-mail de réinitialisation vient d’être envoyé. Pense à vérifier tes spams.")
}

pub async fn reset_password(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let Some(token) = get_session(&ctx).await else { return go("/forgot-password", "error", "Lien expiré ou déjà utilisé. Redemande un e-mail de réinitialisation.") };
    let next = raw(&fd, "new_password");
    let confirm = raw(&fd, "confirm_password");
    if let Some(e) = validate_password(&next) { return go("/reset-password", "error", &e); }
    if next != confirm { return go("/reset-password", "error", "La confirmation ne correspond pas."); }
    let res = supabase_fetch(&ctx, "/auth/v1/user", Opts { method: Some("PUT"), body: Some(json!({ "password": next })), auth: Auth::Token(Some(token)), ..Default::default() }).await;
    if !res.ok { return go("/reset-password", "error", &fr_auth_error(res.error.as_deref())); }
    go("/dashboard", "ok", "Mot de passe modifié. Tu es connecté.")
}

pub async fn change_password(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let current = raw(&fd, "current_password");
    let next = raw(&fd, "new_password");
    let confirm = raw(&fd, "confirm_password");
    let back = "/settings#securite";
    let email = profile.email.clone().unwrap_or_default();
    if email.is_empty() { return go(back, "error", "Compte sans e-mail : changement impossible."); }
    if current.is_empty() { return go(back, "error", "Renseigne ton mot de passe actuel."); }
    if let Some(e) = validate_password(&next) { return go(back, "error", &e); }
    if next != confirm { return go(back, "error", "La confirmation ne correspond pas au nouveau mot de passe."); }
    if next == current { return go(back, "error", "Le nouveau mot de passe doit être différent de l’ancien."); }
    let check = supabase_fetch(&ctx, "/auth/v1/token?grant_type=password", Opts::post_anon(json!({ "email": email, "password": current }))).await;
    let fresh = check.data.clone().filter(|d| check.ok && jstr(d, "access_token").is_some());
    let Some(fresh) = fresh else { return go(back, "error", "Mot de passe actuel incorrect.") };
    let res = supabase_fetch(&ctx, "/auth/v1/user", Opts { method: Some("PUT"), body: Some(json!({ "password": next })), auth: Auth::Token(jstr(&fresh, "access_token").map(String::from)), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &fr_auth_error(res.error.as_deref())); }
    start_session(&ctx, &fresh);
    go(back, "ok", "Mot de passe modifié.")
}

async fn patch_profile(ctx: &Ctx, id: &str, body: Value) -> crate::sb::SbResult {
    rest(ctx, &format!("/profiles?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(body), ..Default::default() }).await
}

pub async fn update_profile(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let username = s(&fd, "username", 24);
    let bio = s(&fd, "bio", 500);
    let windows_version = s(&fd, "windows_version", 120);
    let back = "/settings#profil";
    if !username_ok(&username) { return go(back, "error", USERNAME_MSG); }
    if username.to_lowercase() != profile.username.clone().unwrap_or_default().to_lowercase() && username_taken(&ctx, &username).await { return go(back, "error", "Ce pseudo est déjà pris. Choisis-en un autre."); }
    let nz = |v: String| if v.is_empty() { Value::Null } else { Value::String(v) };
    let res = patch_profile(&ctx, &profile.id, json!({ "username": username, "bio": nz(bio), "windows_version": nz(windows_version), "pc_config": read_pc_config(&fd) })).await;
    if !res.ok { return go(back, "error", &if res.status == 409 { "Ce pseudo est déjà pris.".to_string() } else { format!("Mise à jour impossible : {}", res.error.unwrap_or_default()) }); }
    go(back, "ok", "Profil mis à jour.")
}

pub async fn update_privacy(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let visibility = one_of(&VISIBILITIES, &s(&fd, "friends_visibility", 10)).unwrap_or("public");
    let res = patch_profile(&ctx, &profile.id, json!({ "show_config": on(&fd, "show_config"), "friends_visibility": visibility })).await;
    if !res.ok { return go("/settings#confidentialite", "error", &format!("Mise à jour impossible : {}", res.error.unwrap_or_default())); }
    go("/settings#confidentialite", "ok", "Confidentialité mise à jour.")
}

pub async fn update_notifications(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let res = patch_profile(&ctx, &profile.id, json!({ "notify_major": on(&fd, "notify_major"), "notify_beta": on(&fd, "notify_beta") })).await;
    if !res.ok { return go("/settings#notifications", "error", &format!("Mise à jour impossible : {}", res.error.unwrap_or_default())); }
    go("/settings#notifications", "ok", "Préférences de notifications enregistrées.")
}

pub async fn equip_badge(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let id = s(&fd, "badge_id", 40);
    if !id.is_empty() && badge_by_id(Some(&id)).is_none() { return go("/settings#badges", "error", "Badge inconnu."); }
    if !id.is_empty() && !get_badges_of(&ctx, &profile.id).await.contains(&id) { return go("/settings#badges", "error", "Ce badge n’est pas débloqué."); }
    let res = patch_profile(&ctx, &profile.id, json!({ "badge_title": if id.is_empty() { Value::Null } else { json!(id) } })).await;
    if !res.ok { return go("/settings#badges", "error", &format!("Impossible : {}", res.error.unwrap_or_default())); }
    go("/settings#badges", "ok", if id.is_empty() { "Badge retiré." } else { "Badge équipé." })
}

pub async fn apply_beta(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let motivation = s(&fd, "motivation", 2000);
    let retry = beta_retry_date(profile.beta_rejected_at.as_deref());
    if profile.role == "user" && profile.beta_status == "rejected" {
        if let Some(r) = retry { return go("/dashboard#beta", "error", &format!("Ta dernière candidature a été refusée. Tu pourras postuler à nouveau à partir du {}.", fmt_date(Some(&r.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())))); }
    }
    let eligible = profile.role == "user" && (profile.beta_status == "none" || profile.beta_status == "rejected");
    if !eligible { return go("/dashboard#beta", "error", "Tu ne peux pas postuler pour le moment."); }
    if motivation.encode_utf16().count() < 20 { return go("/dashboard#beta", "error", "Explique ta motivation en au moins 20 caractères."); }
    let res = patch_profile(&ctx, &profile.id, json!({ "beta_status": "pending", "beta_motivation": motivation })).await;
    if !res.ok { return go("/dashboard#beta", "error", &format!("Candidature impossible : {}", res.error.unwrap_or_default())); }
    let uname = profile.username.clone().unwrap_or_default();
    let email = profile.email.clone().unwrap_or_default();
    for admin_email in get_admin_emails(&ctx).await {
        send_email(&admin_email, &format!("Nouvelle candidature Bêta : {}", if uname.is_empty() { &email } else { &uname }), &email_layout("Nouvelle candidature au programme Bêta", &format!(
            "<p><b>Pseudo :</b> {}<br><b>E-mail :</b> {}<br><b>Windows :</b> {}<br><b>Configuration :</b> {}</p>\n         <p><b>Motivation :</b></p>\n         <blockquote style=\"margin:0;padding:12px 16px;background:#f5f3ff;border-left:4px solid #7c3aed;border-radius:6px;white-space:pre-wrap\">{}</blockquote>\n         <p><a href=\"{}/admin?tab=members\" style=\"color:#7c3aed\">Examiner la candidature</a></p>",
            esc(&uname), esc(&email), esc(&profile.windows_version.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| "non renseignée".into())), esc(&pc_one_line(Some(&profile.pc_config))), esc(&motivation), esc(&site_url()))), Some(&email)).await;
    }
    go("/dashboard#beta", "ok", "Candidature envoyée. Tu recevras une réponse par e-mail.")
}

pub async fn review_beta_application(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let decision = s(&fd, "decision", 10);
    if !is_uuid(&user_id) || (decision != "approve" && decision != "reject") { return go("/admin?tab=members", "error", "Requête invalide."); }
    let Some(candidate) = rest(&ctx, &format!("/profiles?id=eq.{user_id}&select=*"), Opts::default()).await.first::<Profile>() else { return go("/admin?tab=members", "error", "Candidat introuvable.") };
    if candidate.beta_status != "pending" { return go("/admin?tab=members", "error", "Cette candidature n’est plus en attente."); }
    let approve = decision == "approve";
    let body = if approve { json!({ "role": "beta", "beta_status": "approved", "beta_rejected_at": null }) } else { json!({ "beta_status": "rejected", "beta_rejected_at": Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string() }) };
    let res = patch_profile(&ctx, &user_id, body).await;
    if !res.ok { return go("/admin?tab=members", "error", &format!("Action impossible : {}", res.error.unwrap_or_default())); }
    let mut note = String::new();
    if let Some(to) = candidate.email.as_deref().filter(|e| !e.is_empty()) {
        let uname = esc(&candidate.username.clone().unwrap_or_default());
        let (subject, title, body_html) = if approve {
            ("Bienvenue dans le programme Bêta de Skript Apps !", "Candidature acceptée 🎉", format!("<p>Salut {uname},</p><p>Ta candidature au programme Bêta-Testeur a été <b>acceptée</b>. Tu as maintenant accès aux versions bêta.</p>\n             <p><a href=\"{}/beta\" style=\"color:#7c3aed\">Ouvrir la zone Bêta-Testeur</a></p>", esc(&site_url())))
        } else {
            ("Ta candidature au programme Bêta", "Candidature non retenue", format!("<p>Salut {uname},</p><p>Merci pour l’intérêt que tu portes à Skript Apps. Ta candidature au programme Bêta n’a pas été retenue pour le moment. Tu pourras postuler à nouveau dans 7 jours.</p>"))
        };
        let mail = send_email(to, subject, &email_layout(title, &body_html), None).await;
        note = mail_warning(mail.ok, mail.err()).to_string();
    }
    go("/admin?tab=members", "ok", &format!("{}{}", if approve { "Candidature acceptée." } else { "Candidature refusée." }, note))
}

pub async fn revoke_beta(Extension(ctx): Extension<Ctx>) -> Response {
    let profile = req!(require_profile(&ctx));
    if profile.role != "beta" { return go("/dashboard#beta", "error", "Tu n’es pas bêta-testeur."); }
    let res = patch_profile(&ctx, &profile.id, json!({ "role": "user", "beta_status": "none" })).await;
    if !res.ok { return go("/dashboard#beta", "error", &format!("Révocation impossible : {}", res.error.unwrap_or_default())); }
    go("/dashboard#beta", "ok", "Ton titre de bêta-testeur a été révoqué.")
}

pub async fn update_role(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let role = one_of(&ROLES, &s(&fd, "role", 12));
    let back = format!("/admin?tab=members&user={user_id}");
    let (true, Some(role)) = (is_uuid(&user_id), role) else { return go("/admin?tab=members", "error", "Requête invalide.") };
    if let Some(m) = check_can_manage(&ctx, &admin, &user_id, "role").await { return go(&back, "error", &m); }
    let res = patch_profile(&ctx, &user_id, json!({ "role": role })).await;
    if !res.ok { return go(&back, "error", &format!("Mise à jour impossible : {}", res.error.unwrap_or_default())); }
    go(&back, "ok", "Rôle mis à jour.")
}

pub async fn set_badges(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let back = format!("/admin?tab=members&user={user_id}");
    if !is_uuid(&user_id) { return go("/admin?tab=members", "error", "Requête invalide."); }
    if let Some(m) = check_can_manage(&ctx, &admin, &user_id, "edit").await { return go(&back, "error", &m); }
    let existing = rest(&ctx, &format!("/user_badges?user_id=eq.{user_id}&select=badge_id,status"), Opts::default()).await;
    let mut current: HashMap<String, String> = HashMap::new();
    for r in existing.rows::<Value>() { if let (Some(b), Some(st)) = (r.get("badge_id").and_then(|v| v.as_str()), r.get("status").and_then(|v| v.as_str())) { current.insert(b.into(), st.into()); } }
    for b in BADGES.iter() {
        let w = s(&fd, &format!("badge_{}", b.id), 10);
        let wanted = if w.is_empty() { "auto".to_string() } else { w };
        if wanted != "auto" && wanted != "granted" && wanted != "blocked" { continue; }
        let had = current.get(b.id).cloned().unwrap_or_else(|| "auto".into());
        if wanted == had { continue; }
        if wanted == "auto" {
            rest(&ctx, &format!("/user_badges?user_id=eq.{user_id}&badge_id=eq.{}", b.id), Opts { method: Some("DELETE"), prefer: Some("return=minimal".into()), ..Default::default() }).await;
        } else {
            rest(&ctx, "/user_badges?on_conflict=user_id,badge_id", Opts { method: Some("POST"), body: Some(json!({ "user_id": user_id, "badge_id": b.id, "status": wanted })), prefer: Some("resolution=merge-duplicates,return=minimal".into()), ..Default::default() }).await;
        }
    }
    go(&back, "ok", "Badges mis à jour.")
}

fn add_calendar(base: chrono::DateTime<Utc>, months: i64) -> chrono::DateTime<Utc> {
    let total = base.year() as i64 * 12 + base.month0() as i64 + months;
    let (y, m0) = ((total.div_euclid(12)) as i32, total.rem_euclid(12) as u32);
    let first = Utc.with_ymd_and_hms(y, m0 + 1, 1, base.hour(), base.minute(), base.second()).unwrap();
    first + Duration::days(base.day() as i64 - 1) + Duration::milliseconds(base.timestamp_subsec_millis() as i64)
}
fn iso(d: chrono::DateTime<Utc>) -> String { d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string() }

pub async fn ban_user(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let actor = req!(require_staff(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let back = safe_path(&s(&fd, "return_to", 200), &format!("/admin?tab=members&user={user_id}"));
    if !is_uuid(&user_id) { return go(&back, "error", "Requête invalide."); }
    let reason_code = s(&fd, "reason", 20);
    let reason = BAN_REASONS.iter().find(|r| r.0 == reason_code);
    let description = s(&fd, "description", 1500);
    let Some(reason) = reason else { return go(&back, "error", "Choisis un motif de bannissement.") };
    if reason_code == "other" && description.encode_utf16().count() < 5 { return go(&back, "error", "Pour le motif « Autre », la description est obligatoire."); }
    let evidence: Vec<String> = s(&fd, "evidence_paths", 600).split(',').map(|p| p.trim().to_string()).filter(|p| is_evidence_path(p)).take(5).collect();
    let is_admin = actor.role == "admin";
    let permanent = on(&fd, "permanent");
    if permanent && !is_admin { return go(&back, "error", "Un modérateur ne peut pas bannir définitivement (30 jours maximum)."); }
    let mut until: Option<String> = None;
    if !permanent {
        let amt_s = s(&fd, "amount", 6);
        let amount_f = if amt_s.is_empty() { 0.0 } else { amt_s.parse::<f64>().unwrap_or(f64::NAN) };
        let amount = amount_f.floor();
        let unit = s(&fd, "unit", 10);
        if !amount.is_finite() || amount < 1.0 || amount > 1000.0 { return go(&back, "error", "Durée invalide (1 à 1000)."); }
        let a = amount as i64;
        let now = Utc::now();
        let d = match unit.as_str() {
            "hours" => now + Duration::hours(a), "days" => now + Duration::days(a), "weeks" => now + Duration::days(7 * a),
            "months" => add_calendar(now, a), "years" => add_calendar(now, a * 12),
            _ => return go(&back, "error", "Unité de durée invalide."),
        };
        if !is_admin && d.timestamp_millis() > now.timestamp_millis() + 30 * 86_400_000 + 60_000 { return go(&back, "error", "Un modérateur ne peut pas bannir pour plus de 30 jours."); }
        until = Some(iso(d));
    }
    let res = supabase_fetch(&ctx, "/rest/v1/rpc/apply_ban", Opts::post(json!({ "target": user_id, "perm": permanent, "until_ts": until, "reason_label": reason.1, "descr": description, "shots": evidence }))).await;
    if !res.ok { return go(&back, "error", &format!("Bannissement impossible : {}", res.error.unwrap_or_default())); }
    go(&back, "ok", &if permanent { "Compte banni définitivement.".to_string() } else { format!("Compte banni jusqu’au {}.", fmt_date(until.as_deref())) })
}

pub fn is_evidence_path(p: &str) -> bool {
    let Some((stem, ext)) = p.rsplit_once('.') else { return false };
    stem.chars().count() == 36 && stem.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c) || c == '-') && ["png", "jpg", "webp", "gif"].contains(&ext)
}

pub async fn unban_user(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let back = safe_path(&s(&fd, "return_to", 200), &format!("/admin?tab=members&user={user_id}"));
    if !is_uuid(&user_id) { return go("/admin?tab=members", "error", "Requête invalide."); }
    let res = supabase_fetch(&ctx, "/rest/v1/rpc/lift_ban", Opts::post(json!({ "target": user_id }))).await;
    if !res.ok { return go(&back, "error", &format!("Impossible : {}", res.error.unwrap_or_default())); }
    go(&back, "ok", "Compte débanni.")
}

fn jlen(v: &str) -> usize { v.encode_utf16().count() }
fn nz(v: String) -> Value { if v.is_empty() { Value::Null } else { Value::String(v) } }
fn now_iso() -> String { iso(Utc::now()) }
fn e(v: &Option<String>) -> String { esc(v.as_deref().unwrap_or("")) }
fn rerr(r: &crate::sb::SbResult) -> String { r.error.clone().unwrap_or_default() }

pub async fn delete_account(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    if !is_uuid(&user_id) { return go("/admin?tab=members", "error", "Requête invalide."); }
    if let Some(m) = check_can_manage(&ctx, &admin, &user_id, "delete").await { return go(&format!("/admin?tab=members&user={user_id}"), "error", &m); }
    let res = supabase_fetch(&ctx, "/rest/v1/rpc/admin_delete_user", Opts::post(json!({ "target": user_id }))).await;
    if !res.ok { return go(&format!("/admin?tab=members&user={user_id}"), "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=members", "ok", "Compte supprimé définitivement.")
}

pub async fn admin_update_profile(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let user_id = s(&fd, "user_id", 50);
    let back = format!("/admin?tab=members&user={user_id}");
    if !is_uuid(&user_id) { return go("/admin?tab=members", "error", "Requête invalide."); }
    if let Some(m) = check_can_manage(&ctx, &admin, &user_id, "edit").await { return go(&back, "error", &m); }
    let username = s(&fd, "username", 24);
    let bio = s(&fd, "bio", 500);
    let windows_version = s(&fd, "windows_version", 120);
    if !username_ok(&username) { return go(&back, "error", USERNAME_MSG); }
    let current = rest(&ctx, &format!("/profiles?id=eq.{user_id}&select=username"), Opts::default()).await.rows::<Value>().first().and_then(|r| r.get("username").and_then(|v| v.as_str()).map(String::from)).unwrap_or_default();
    if username.to_lowercase() != current.to_lowercase() && username_taken(&ctx, &username).await { return go(&back, "error", "Ce pseudo est déjà pris."); }
    let res = patch_profile(&ctx, &user_id, json!({ "username": username, "bio": nz(bio), "windows_version": nz(windows_version), "pc_config": read_pc_config(&fd) })).await;
    if !res.ok { return go(&back, "error", &if res.status == 409 { "Ce pseudo est déjà pris.".to_string() } else { format!("Mise à jour impossible : {}", rerr(&res)) }); }
    go(&back, "ok", "Profil du membre mis à jour.")
}

pub async fn submit_appeal(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let Some(profile) = crate::sb::get_current_profile(&ctx).await else { return go("/login", "error", "Connecte-toi pour continuer.") };
    if !is_banned(Some(&profile)) { return go("/dashboard", "error", "Ton compte n’est pas banni."); }
    let message = s(&fd, "message", 3000);
    if jlen(&message) < 30 { return go("/appeal", "error", "Explique pourquoi tu devrais être réintégré (30 caractères minimum)."); }
    let res = supabase_fetch(&ctx, "/rest/v1/rpc/submit_appeal", Opts::post(json!({ "msg": message }))).await;
    if !res.ok { return go("/appeal", "error", &res.error.clone().unwrap_or_else(|| "Envoi impossible.".into())); }
    let uname = profile.username.clone().unwrap_or_default();
    let email = profile.email.clone().unwrap_or_default();
    for to in get_admin_emails(&ctx).await {
        send_email(&to, &format!("Contestation de bannissement : {}", if uname.is_empty() { &email } else { &uname }), &email_layout("Contestation de bannissement", &format!(
            "<p><b>Compte :</b> {} ({})<br><b>Sanction :</b> {}</p>\n         <p><b>Message :</b></p>\n         <blockquote style=\"margin:0;padding:12px 16px;background:#f5f3ff;border-left:4px solid #7c3aed;border-radius:6px;white-space:pre-wrap\">{}</blockquote>\n         <p><a href=\"{}/admin?tab=bans\" style=\"color:#7c3aed\">Ouvrir les bannissements</a></p>",
            esc(&uname), esc(&email), esc(&ban_message(&profile)), esc(&message), esc(&site_url()))), Some(&email)).await;
    }
    go("/appeal", "ok", "Contestation envoyée aux administrateurs. Tu seras informé de leur décision.")
}

pub async fn handle_appeal(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    let decision = s(&fd, "decision", 10);
    let back = "/admin?tab=bans";
    if !is_uuid(&id) || (decision != "accept" && decision != "reject") { return go(back, "error", "Requête invalide."); }
    let found = rest(&ctx, &format!("/ban_appeals?select=user_id,status&id=eq.{id}"), Opts::default()).await.rows::<Value>().into_iter().next();
    let Some(appeal) = found else { return go(back, "error", "Contestation introuvable.") };
    let (uid, status) = (appeal.get("user_id").and_then(|v| v.as_str()).unwrap_or("").to_string(), appeal.get("status").and_then(|v| v.as_str()).unwrap_or(""));
    if status != "open" { return go(back, "error", "Cette contestation a déjà été traitée."); }
    if decision == "accept" {
        let lift = supabase_fetch(&ctx, "/rest/v1/rpc/lift_ban", Opts::post(json!({ "target": uid }))).await;
        if !lift.ok { return go(back, "error", &format!("Impossible de lever le bannissement : {}", rerr(&lift))); }
    }
    let res = rest(&ctx, &format!("/ban_appeals?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "status": if decision == "accept" { "accepted" } else { "rejected" }, "handled_by": admin.id, "handled_at": now_iso() })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &format!("Impossible : {}", rerr(&res))); }
    let user = rest(&ctx, &format!("/profiles?select=email,username&id=eq.{uid}"), Opts::default()).await.rows::<Value>().into_iter().next();
    let mut note = String::new();
    if let Some(u) = user {
        if let Some(to) = jstr(&u, "email") {
            let uname = esc(u.get("username").and_then(|v| v.as_str()).unwrap_or(""));
            let acc = decision == "accept";
            let mail = send_email(to, if acc { "Ton bannissement a été levé" } else { "Réponse à ta contestation" }, &email_layout(if acc { "Bannissement levé" } else { "Contestation refusée" },
                &if acc { format!("<p>Salut {uname},</p><p>Ta contestation a été acceptée : ton compte est de nouveau accessible.</p>") } else { format!("<p>Salut {uname},</p><p>Après examen, les administrateurs ont maintenu ton bannissement.</p>") }), None).await;
            note = mail_warning(mail.ok, mail.err()).to_string();
        }
    }
    go(back, "ok", &format!("{}{}", if decision == "accept" { "Contestation acceptée : compte débanni." } else { "Contestation refusée." }, note))
}

pub async fn toggle_pin_idea(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    let pin = s(&fd, "pin", 2) == "1";
    if !is_uuid(&id) { return go("/admin?tab=ideas", "error", "Requête invalide."); }
    if pin {
        let row = rest(&ctx, &format!("/feature_requests?select=status&id=eq.{id}"), Opts::default()).await.rows::<Value>();
        if row.first().and_then(|r| r["status"].as_str()).is_none_or(crate::format::idea_closed) { return go("/admin?tab=ideas", "error", "Une idée fermée ne peut pas être épinglée."); }
    }
    let res = rest(&ctx, &format!("/feature_requests?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "pinned_at": if pin { json!(now_iso()) } else { Value::Null } })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=ideas", "error", &format!("Impossible : {}", rerr(&res))); }
    go("/admin?tab=ideas", "ok", if pin { "Idée épinglée en haut du fil." } else { "Idée désépinglée." })
}

pub async fn submit_bug_report(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let channel = if s(&fd, "channel", 10) == "beta" { "beta" } else { "stable" };
    let profile = crate::sb::get_current_profile(&ctx).await;
    let raw_app = s(&fd, "app", 60);
    let raw_app = if raw_app.is_empty() { crate::data::DB_APP_SLUG.to_string() } else { raw_app };
    let Some(app) = crate::data::get_logiciel_by_slug(&raw_app) else { return go("/bug", "error", "Application inconnue.") };
    let app_slug = app.slug.clone();
    let back = if channel == "beta" { format!("/beta?app={app_slug}#beta-bugs") } else { format!("/bug?app={app_slug}") };
    if !s(&fd, "website", 100).is_empty() { return go(&back, "ok", "Bug signalé, merci !"); }
    let bug_locks = get_app_locks(&ctx, &app.slug).await;
    if (channel == "beta" && bug_locks.bugs_beta) || (channel != "beta" && bug_locks.bugs_stable) { return go(&back, "error", "Les rapports de bug sont temporairement désactivés pour cette application."); }
    if let Some(p) = &profile { if is_banned(Some(p)) { return go(&back, "error", &ban_message(p)); } }
    if channel == "beta" && !profile.as_ref().map(|p| p.role == "beta" || p.role == "admin").unwrap_or(false) { return go(&back, "error", "Réservé aux bêta-testeurs."); }
    let title = s(&fd, "title", 140);
    let description = s(&fd, "description", 4000);
    let severity = one_of(&SEVERITIES, &s(&fd, "severity", 10)).unwrap_or("normal");
    let app_version = s(&fd, "app_version", 40);
    let windows_version = s(&fd, "windows_version", 120);
    let contact = s(&fd, "contact", 200);
    let screenshot = s(&fd, "screenshot_path", 80);
    if !screenshot.is_empty() && !is_evidence_path(&screenshot) { return go(&back, "error", "Capture d’écran invalide."); }
    let pc = read_pc_config(&fd);
    if jlen(&title) < 4 { return go(&back, "error", "Donne un titre au bug (4 caractères minimum)."); }
    if jlen(&description) < 15 { return go(&back, "error", "Décris le bug en au moins 15 caractères."); }
    let allowed = if channel == "beta" { get_beta_versions(&ctx, &app.slug).await } else { get_public_versions(&ctx, &app.slug).await };
    if !allowed.contains(&app_version) { return go(&back, "error", "Choisis une version dans la liste proposée."); }
    let res = rest(&ctx, "/bug_reports", Opts { method: Some("POST"), auth: if profile.is_some() { Auth::Session } else { Auth::Token(None) }, prefer: Some("return=minimal".into()), body: Some(json!({
        "user_id": profile.as_ref().map(|p| p.id.clone()), "title": title, "description": description, "severity": severity, "channel": channel, "app": app.slug, "app_version": app_version,
        "windows_version": nz(windows_version.clone()), "pc_config": pc, "contact": if profile.is_some() { Value::Null } else { nz(contact.clone()) }, "screenshot_path": nz(screenshot) })), ..Default::default() }).await;
    if !res.ok { return go(&back, "error", &format!("Envoi impossible : {}", rerr(&res))); }
    let reply = profile.as_ref().and_then(|p| p.email.clone()).or_else(|| if contact.is_empty() { None } else { Some(contact.clone()) });
    let from = match &profile { Some(p) => format!("{} ({})", e(&p.username), e(&p.email)), None => format!("Anonyme {}", if contact.is_empty() { String::new() } else { format!("({})", esc(&contact)) }) };
    for to in get_staff_emails(&ctx).await {
        send_email(&to, &format!("[{} {}Bug {}] {}", app.nom, if channel == "beta" { "BÊTA " } else { "" }, severity, title), &email_layout("Nouveau rapport de bug", &format!(
            "<p><b>De :</b> {}<br><b>Sévérité :</b> {}<br><b>Application :</b> {}<br><b>Version de l’app :</b> {}<br><b>Windows :</b> {}<br><b>Configuration :</b> {}</p>\n         <p><b>{}</b></p>\n         <blockquote style=\"margin:0;padding:12px 16px;background:#f9fafb;border-left:4px solid #dc2626;border-radius:6px;white-space:pre-wrap\">{}</blockquote>\n         <p><a href=\"{}/admin?tab=bugs\" style=\"color:#7c3aed\">Ouvrir la gestion des bugs</a></p>",
            from, esc(severity), esc(&app.nom), esc(&app_version), esc(if windows_version.is_empty() { "—" } else { &windows_version }), esc(&pc_one_line(Some(&pc))), esc(&title), esc(&description), esc(&site_url()))), reply.as_deref()).await;
    }
    go(&back, "ok", "Bug signalé, merci !")
}

pub async fn update_bug(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    let status = one_of(&BUG_STATUSES, &s(&fd, "status", 20));
    let note = s(&fd, "admin_note", 2000);
    let (true, Some(status)) = (is_uuid(&id), status) else { return go("/admin?tab=bugs", "error", "Requête invalide.") };
    let res = rest(&ctx, &format!("/bug_reports?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "status": status, "admin_note": nz(note) })), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=bugs", "error", &format!("Mise à jour impossible : {}", rerr(&res))); }
    go("/admin?tab=bugs", "ok", "Bug mis à jour.")
}

pub async fn delete_bug(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=bugs", "error", "Requête invalide."); }
    let row = rest(&ctx, &format!("/bug_reports?select=screenshot_path&id=eq.{id}"), Opts::default()).await.rows::<Value>().into_iter().next();
    if let Some(shot) = row.as_ref().and_then(|r| jstr(r, "screenshot_path")) { supabase_fetch(&ctx, &format!("/storage/v1/object/bug-screenshots/{shot}"), Opts { method: Some("DELETE"), ..Default::default() }).await; }
    let res = rest(&ctx, &format!("/bug_reports?id=eq.{id}"), Opts { method: Some("DELETE"), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=bugs", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=bugs", "ok", "Bug supprimé définitivement.")
}

async fn notify_release(ctx: &Ctx, app_nom: &str, app_slug: &str, version: &str, title: &str, channel: &str, typ: &str, setup: &str, portable: &str) -> String {
    let major = channel == "stable" && typ == "major";
    let beta = channel == "beta";
    if !major && !beta { return String::new(); }
    let filter = if major { "notify_major=eq.true" } else { "notify_beta=eq.true&role=in.(beta,admin)" };
    let r = rest(ctx, &format!("/profiles?select=email&{filter}&email=not.is.null&limit=5000"), Opts::default()).await;
    let emails: Vec<String> = r.rows::<Value>().iter().filter_map(|p| jstr(p, "email").map(String::from)).collect();
    if emails.is_empty() { return String::new(); }
    let mut links: Vec<String> = vec![];
    if !setup.is_empty() { links.push(format!("<a href=\"{}\" style=\"color:#7c3aed\">Installateur</a>", esc(setup))); }
    if !portable.is_empty() { links.push(format!("<a href=\"{}\" style=\"color:#7c3aed\">Version portable</a>", esc(portable))); }
    let links = links.join(" · ");
    let html = email_layout(
        &if major { format!("{} {} est disponible", esc(app_nom), esc(version)) } else { format!("Nouvelle bêta de {} : {}", esc(app_nom), esc(version)) },
        &format!("<p><b>{}</b></p>{}\n     {}\n     <p><a href=\"{}{}\" style=\"color:#7c3aed\">Voir les notes de version</a></p>\n     <p style=\"font-size:12px;color:#9ca3af\">Tu peux désactiver ces e-mails dans Paramètres > Notifications.</p>",
            esc(title), if links.is_empty() { String::new() } else { format!("<p>{links}</p>") },
            if beta { "<p style=\"padding:10px 12px;background:#fff7ed;border-left:4px solid #f59e0b;border-radius:6px\">⚠️ Version non stable : téléchargement non recommandé si tu as des fichiers importants, une perte de données peut arriver sur une version bêta.</p>" } else { "" },
            esc(&site_url()), if major { format!("/{app_slug}/changelogs") } else { format!("/beta?app={app_slug}") }));
    let res = send_batch_email(&emails, &if major { format!("{app_nom} {version} : mise à jour majeure") } else { format!("Nouvelle bêta de {app_nom} : {version}") }, &html).await;
    if res.ok { format!(" {} e-mail(s) de notification envoyé(s).", res.sent) } else { " (notifications non envoyées : domaine non vérifié chez Resend ?)".to_string() }
}

/// Cible d'une version : une application, ou le site internet.
fn release_target(slug: &str) -> Option<(String, String)> {
    if slug == "site" { return Some(("Site internet".to_string(), "site".to_string())); }
    crate::data::get_logiciel_by_slug(slug).map(|a| (a.nom.clone(), a.slug.clone()))
}

pub async fn create_changelog(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let version = s(&fd, "version", 30);
    let title = s(&fd, "title", 140);
    let release_type = one_of(&RELEASE_TYPES, &s(&fd, "release_type", 10));
    let channel = one_of(&CHANNELS, &s(&fd, "channel", 10));
    let download_url = s(&fd, "download_url", 500);
    let portable_url = s(&fd, "portable_url", 500);
    let content = s(&fd, "content", 10000);
    let published_raw = s(&fd, "published_at", 40);
    let app_slug = s(&fd, "app", 60);
    let Some((app_nom, app_id)) = release_target(&app_slug) else { return go("/admin?tab=changelogs", "error", "Choisis l’application ou le site concerné.") };
    let (false, false, Some(release_type), Some(channel)) = (version.is_empty(), title.is_empty(), release_type, channel) else { return go("/admin?tab=changelogs", "error", "Version, titre, type et canal sont obligatoires.") };
    let mac_url = s(&fd, "mac_url", 500);
    let mac_portable_url = s(&fd, "mac_portable_url", 500);
    let linux_url = s(&fd, "linux_url", 500);
    let linux_portable_url = s(&fd, "linux_portable_url", 500);
    if [&download_url, &portable_url, &mac_url, &mac_portable_url, &linux_url, &linux_portable_url].iter().any(|u| !u.is_empty() && !is_http_url(u)) { return go("/admin?tab=changelogs", "error", "Les liens de téléchargement doivent commencer par http(s)://.") }

    // le site internet n'a rien à télécharger : liens facultatifs, canal stable seulement
    if app_id == "site" && channel != "stable" { return go("/admin?tab=changelogs", "error", "Une version du site se publie sur le canal stable."); }
    if app_id != "site" && (download_url.is_empty() || portable_url.is_empty()) { return go("/admin?tab=changelogs", "error", "Les deux liens Windows (setup et portable) sont obligatoires pour publier une version."); }
    let res = rest(&ctx, "/changelogs", Opts::post(json!({
        "version": version, "title": title, "release_type": release_type, "channel": channel, "app": app_id, "content": nz(content), "download_url": nz(download_url.clone()), "portable_url": nz(portable_url.clone()), "mac_url": nz(mac_url), "mac_portable_url": nz(mac_portable_url), "linux_url": nz(linux_url), "linux_portable_url": nz(linux_portable_url),
        "is_published": true, "published_at": crate::format::paris_local_to_iso(&published_raw).unwrap_or_else(now_iso) }))).await;
    if !res.ok { return go("/admin?tab=changelogs", "error", &format!("Publication impossible : {}", rerr(&res))); }
    let note = if app_id == "site" { String::new() } else { notify_release(&ctx, &app_nom, &app_id, &version, &title, channel, release_type, &download_url, &portable_url).await };
    go("/admin?tab=changelogs", "ok", &format!("{} {version} publiée ({channel}).{note}", app_nom))
}

pub async fn update_changelog(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    let version = s(&fd, "version", 30);
    let title = s(&fd, "title", 140);
    let release_type = one_of(&RELEASE_TYPES, &s(&fd, "release_type", 10));
    let channel = one_of(&CHANNELS, &s(&fd, "channel", 10));
    let download_url = s(&fd, "download_url", 500);
    let portable_url = s(&fd, "portable_url", 500);
    let content = s(&fd, "content", 10000);
    let published_raw = s(&fd, "published_at", 40);
    let app_slug = s(&fd, "app", 60);
    let Some((_, app_id)) = release_target(&app_slug) else { return go("/admin?tab=changelogs", "error", "Choisis l’application ou le site concerné.") };
    let (true, false, false, Some(release_type), Some(channel)) = (is_uuid(&id), version.is_empty(), title.is_empty(), release_type, channel) else { return go("/admin?tab=changelogs", "error", "Version, titre, type et canal sont obligatoires.") };
    let mac_url = s(&fd, "mac_url", 500);
    let mac_portable_url = s(&fd, "mac_portable_url", 500);
    let linux_url = s(&fd, "linux_url", 500);
    let linux_portable_url = s(&fd, "linux_portable_url", 500);
    if [&download_url, &portable_url, &mac_url, &mac_portable_url, &linux_url, &linux_portable_url].iter().any(|u| !u.is_empty() && !is_http_url(u)) { return go("/admin?tab=changelogs", "error", "Les liens de téléchargement doivent commencer par http(s)://.") }

    if app_id != "site" && on(&fd, "is_published") && (download_url.is_empty() || portable_url.is_empty()) { return go("/admin?tab=changelogs", "error", "Les deux liens Windows (setup et portable) sont obligatoires pour une version publiée."); }
    let mut body = json!({ "version": version, "title": title, "release_type": release_type, "channel": channel, "app": app_id, "content": nz(content), "download_url": nz(download_url), "portable_url": nz(portable_url), "mac_url": nz(mac_url), "mac_portable_url": nz(mac_portable_url), "linux_url": nz(linux_url), "linux_portable_url": nz(linux_portable_url), "is_published": on(&fd, "is_published") });
    if let Some(p) = crate::format::paris_local_to_iso(&published_raw) { body["published_at"] = json!(p); }
    let res = rest(&ctx, &format!("/changelogs?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(body), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=changelogs", "error", &format!("Modification impossible : {}", rerr(&res))); }
    go("/admin?tab=changelogs", "ok", &format!("Version {version} modifiée."))
}

pub async fn delete_changelog(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=changelogs", "error", "Requête invalide."); }
    let res = rest(&ctx, &format!("/changelogs?id=eq.{id}"), Opts { method: Some("DELETE"), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=changelogs", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=changelogs", "ok", "Version supprimée.")
}

pub async fn create_news(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let title = s(&fd, "title", 160);
    let slug_in = s(&fd, "slug", 100);
    let slug = slugify(if slug_in.is_empty() { &title } else { &slug_in });
    let summary = s(&fd, "summary", 400);
    let content = s(&fd, "content", 20000);
    let scope = { let a = s(&fd, "app", 60); if crate::data::valid_scope(&a) { a } else { "general".to_string() } };
    if title.is_empty() || slug.is_empty() { return go("/admin?tab=news", "error", "Le titre est obligatoire."); }
    let res = rest(&ctx, "/news", Opts::post(json!({ "title": title, "slug": slug, "summary": nz(summary), "content": nz(content), "author_id": admin.id, "is_published": true, "app": scope }))).await;
    if !res.ok { return go("/admin?tab=news", "error", &if res.status == 409 { "Ce slug existe déjà, choisis-en un autre.".to_string() } else { format!("Publication impossible : {}", rerr(&res)) }); }
    go("/admin?tab=news", "ok", "Actualité publiée.")
}

pub async fn update_news(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    let title = s(&fd, "title", 160);
    let slug_in = s(&fd, "slug", 100);
    let slug = slugify(if slug_in.is_empty() { &title } else { &slug_in });
    let summary = s(&fd, "summary", 400);
    let content = s(&fd, "content", 20000);
    let scope = { let a = s(&fd, "app", 60); if crate::data::valid_scope(&a) { a } else { "general".to_string() } };
    if !is_uuid(&id) || title.is_empty() || slug.is_empty() { return go("/admin?tab=news", "error", "Le titre est obligatoire."); }
    let res = rest(&ctx, &format!("/news?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "title": title, "slug": slug, "summary": nz(summary), "content": nz(content), "is_published": on(&fd, "is_published"), "app": scope })), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=news", "error", &if res.status == 409 { "Ce slug existe déjà, choisis-en un autre.".to_string() } else { format!("Modification impossible : {}", rerr(&res)) }); }
    go("/admin?tab=news", "ok", "Actualité modifiée.")
}

pub async fn delete_news(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=news", "error", "Requête invalide."); }
    let res = rest(&ctx, &format!("/news?id=eq.{id}"), Opts { method: Some("DELETE"), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=news", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=news", "ok", "Actualité supprimée.")
}

pub async fn create_feature_request(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let profile = req!(require_profile(&ctx));
    let app = { let a = s(&fd, "app", 60); if a.is_empty() { "suite".to_string() } else { a.to_lowercase() } };
    if app != "suite" && crate::data::get_logiciel_by_slug(&app).is_none() { return go("/roadmap", "error", "Application inconnue."); }
    let back = if app == "suite" { "/roadmap".to_string() } else { format!("/roadmap?app={app}") };
    let locked = if app == "suite" { get_locks(&ctx).await.ideas } else { get_app_locks(&ctx, &app).await.ideas };
    if locked { return go(&back, "error", "Les nouvelles idées sont temporairement désactivées pour cette application."); }
    let title = s(&fd, "title", 120);
    let description = s(&fd, "description", 2000);
    if jlen(&title) < 4 { return go(&back, "error", "Donne un titre à ton idée (4 caractères minimum)."); }
    let res = rest(&ctx, "/feature_requests", Opts::post(json!({ "user_id": profile.id, "title": title, "description": nz(description), "app": app }))).await;
    if !res.ok { return go(&back, "error", &format!("Idée non enregistrée : {}", rerr(&res))); }
    go(&back, "ok", "Idée proposée, merci !")
}

pub async fn update_feature_status(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    let status = one_of(&FEATURE_STATUSES, &s(&fd, "status", 20));
    let (true, Some(status)) = (is_uuid(&id), status) else { return go("/admin?tab=ideas", "error", "Requête invalide.") };
    let res = rest(&ctx, &format!("/feature_requests?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(if crate::format::idea_closed(status) { json!({ "status": status, "pinned_at": Value::Null }) } else { json!({ "status": status }) }), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=ideas", "error", &format!("Mise à jour impossible : {}", rerr(&res))); }
    go("/admin?tab=ideas", "ok", "Statut de l’idée mis à jour.")
}

pub async fn delete_feature_request(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_staff(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=ideas", "error", "Requête invalide."); }
    let res = rest(&ctx, &format!("/feature_requests?id=eq.{id}"), Opts { method: Some("DELETE"), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=ideas", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=ideas", "ok", "Idée supprimée du fil.")
}

pub async fn save_idea_note(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let staff = req!(require_staff(&ctx));
    let id = s(&fd, "feature_id", 50);
    let note = s(&fd, "note", 1000);
    if !is_uuid(&id) { return go("/admin?tab=ideas", "error", "Requête invalide."); }
    let res = if !note.is_empty() {
        rest(&ctx, "/idea_notes?on_conflict=feature_id", Opts { method: Some("POST"), body: Some(json!({ "feature_id": id, "note": note, "updated_by": staff.id, "updated_at": now_iso() })), prefer: Some("resolution=merge-duplicates,return=minimal".into()), ..Default::default() }).await
    } else {
        rest(&ctx, &format!("/idea_notes?feature_id=eq.{id}"), Opts { method: Some("DELETE"), prefer: Some("return=minimal".into()), ..Default::default() }).await
    };
    if !res.ok { return go("/admin?tab=ideas", "error", &format!("Impossible : {}", rerr(&res))); }
    go("/admin?tab=ideas", "ok", if !note.is_empty() { "Note enregistrée : l’auteur de l’idée peut la voir." } else { "Note supprimée." })
}

pub async fn save_locks(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let now = now_iso();
    let mut rows: Vec<(String, bool)> = LOCK_DEFS.iter().map(|d| (d.0.to_string(), on(&fd, d.0))).collect();
    for a in crate::data::get_all_logiciels() {
        for d in crate::locks::APP_LOCK_DEFS.iter() {
            let key = crate::locks::app_lock_key(&a.slug, d.0);
            let en = on(&fd, &key);
            rows.push((key, en));
        }
    }
    for f in crate::locks::DRAFT_CATALOG.categories.iter().flat_map(|c| c.features.iter()).filter(|f| f.fixe.is_none()) {
        let key = crate::locks::feature_key(&f.id);
        let en = on(&fd, &key);
        rows.push((key, en));
    }
    let body = Value::Array(rows.iter().map(|(k, en)| json!({ "key": k, "enabled": en, "updated_by": admin.id, "updated_at": now })).collect());
    let res = rest(&ctx, "/site_settings?on_conflict=key", Opts { method: Some("POST"), body: Some(body), prefer: Some("resolution=merge-duplicates,return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=settings", "error", &format!("Enregistrement impossible : {}", rerr(&res))); }
    let active = rows.iter().filter(|r| r.1).count();
    go("/admin?tab=settings", "ok", &if active > 0 { format!("Restrictions enregistrées ({active} active{}).", if active > 1 { "s" } else { "" }) } else { "Toutes les fonctions sont actives.".to_string() })
}

pub async fn save_app_config(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let slug = s(&fd, "app", 60);
    let Some(app) = crate::data::get_logiciel_by_slug(&slug) else { return go("/admin?tab=changelogs", "error", "Application inconnue.") };
    let Some(kind) = crate::data::CfgKind::from_code(&s(&fd, "kind", 3)) else { return go("/admin?tab=changelogs", "error", "Requête invalide.") };
    let defaults = match kind { crate::data::CfgKind::Min => &app.config_min, crate::data::CfgKind::Rec => &app.config };
    let now = now_iso();
    let mut upserts: Vec<Value> = vec![];
    let mut resets: Vec<String> = vec![];
    for (key, _) in crate::data::CFG_FIELDS.iter() {
        let v = s(&fd, &format!("cfg_{key}"), 300);
        let default = defaults.get(*key).cloned().unwrap_or_default();
        if v.is_empty() || v == default { resets.push(kind.field(key)); }
        else { upserts.push(json!({ "app": app.slug, "field": kind.field(key), "value": v, "updated_by": admin.id, "updated_at": now })); }
    }
    if !upserts.is_empty() {
        let res = rest(&ctx, "/app_configs?on_conflict=app,field", Opts { method: Some("POST"), body: Some(Value::Array(upserts)), prefer: Some("resolution=merge-duplicates,return=minimal".into()), ..Default::default() }).await;
        if !res.ok { return go("/admin?tab=changelogs", "error", &format!("Enregistrement impossible : {}", rerr(&res))); }
    }
    if !resets.is_empty() {
        let res = rest(&ctx, &format!("/app_configs?app=eq.{}&field=in.({})", app.slug, resets.join(",")), Opts { method: Some("DELETE"), ..Default::default() }).await;
        if !res.ok { return go("/admin?tab=changelogs", "error", &format!("Enregistrement impossible : {}", rerr(&res))); }
    }
    go(&format!("/admin?tab=changelogs&cfg={}#cfg-{}", app.slug, app.slug), "ok", &format!("{} de {} enregistrée.", kind.title(), app.nom))
}

const LEVELS: [&str; 4] = ["low", "medium", "high", "special"];
const AUDIENCES: [&str; 4] = ["admin", "moderator", "beta", "all"];

/// « Où afficher » : tout, le site seul, ou une application connue
fn announcement_scope(fd: &Fd) -> Option<String> {
    let v = s(fd, "scope", 60);
    (v == "all" || v == "site" || crate::data::get_logiciel_by_slug(&v).is_some()).then_some(v)
}

pub async fn create_announcement(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let title = s(&fd, "title", 120);
    let message = s(&fd, "message", 600);
    let level = one_of(&LEVELS, &s(&fd, "level", 10));
    let audience = one_of(&AUDIENCES, &s(&fd, "audience", 10));
    let amt_s = s(&fd, "amount", 6);
    let amount = (if amt_s.is_empty() { 0.0 } else { amt_s.parse::<f64>().unwrap_or(f64::NAN) }).floor();
    let unit = s(&fd, "unit", 10);
    let back = "/admin?tab=announcements";
    if jlen(&message) < 3 { return go(back, "error", "Écris le texte de l’annonce."); }
    let Some(level) = level else { return go(back, "error", "Choisis une importance.") };
    let Some(audience) = audience else { return go(back, "error", "Choisis à qui la bannière s’adresse.") };
    let Some(scope) = announcement_scope(&fd) else { return go(back, "error", "Choisis où afficher l’annonce.") };
    let now = Utc::now();
    // une date précise et future est prioritaire sur la durée
    let until = crate::format::paris_local_to_iso(&s(&fd, "ends_at", 40)).filter(|d| crate::format::ms(d) > now.timestamp_millis());
    let ends_at = match until {
        Some(d) => d,
        None => {
            if !amount.is_finite() || amount < 1.0 || amount > 1000.0 { return go(back, "error", "Durée invalide (1 à 1000)."); }
            let a = amount as i64;
            iso(match unit.as_str() { "hours" => now + Duration::hours(a), "days" => now + Duration::days(a), "weeks" => now + Duration::days(7 * a), "months" => add_calendar(now, a), _ => return go(back, "error", "Unité de durée invalide.") })
        }
    };
    let res = rest(&ctx, "/announcements", Opts { method: Some("POST"), body: Some(json!({ "title": title, "message": message, "level": level, "audience": audience, "scope": scope, "starts_at": iso(now), "ends_at": ends_at, "created_by": admin.id })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &format!("Publication impossible : {}", rerr(&res))); }
    go(back, "ok", "Annonce publiée.")
}

pub async fn update_announcement(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    let title = s(&fd, "title", 120);
    let message = s(&fd, "message", 600);
    let level = one_of(&LEVELS, &s(&fd, "level", 10));
    let audience = one_of(&AUDIENCES, &s(&fd, "audience", 10));
    let ends_at = crate::format::paris_local_to_iso(&s(&fd, "ends_at", 40));
    let back = "/admin?tab=announcements";
    let Some(scope) = announcement_scope(&fd) else { return go(back, "error", "Choisis où afficher l’annonce.") };
    let (true, true, Some(level), Some(audience), Some(ends_at)) = (is_uuid(&id), jlen(&message) >= 3, level, audience, ends_at) else { return go(back, "error", "Texte, importance, public et date de fin sont obligatoires.") };
    let res = rest(&ctx, &format!("/announcements?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "title": title, "message": message, "level": level, "audience": audience, "scope": scope, "ends_at": ends_at })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &format!("Modification impossible : {}", rerr(&res))); }
    go(back, "ok", "Annonce modifiée.")
}

pub async fn delete_announcement(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=announcements", "error", "Requête invalide."); }
    let res = rest(&ctx, &format!("/announcements?id=eq.{id}"), Opts { method: Some("DELETE"), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=announcements", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=announcements", "ok", "Annonce supprimée.")
}


const WARN_LEVELS: [&str; 3] = ["medium", "high", "special"];

fn warn_scope_ok(scope: &str) -> bool { scope == "site" || crate::data::get_logiciel_by_slug(scope).is_some() }

pub async fn create_warning(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    let admin = req!(require_admin(&ctx));
    let scope = s(&fd, "scope", 60);
    let title = s(&fd, "title", 120);
    let description = s(&fd, "description", 1000);
    let level = one_of(&WARN_LEVELS, &s(&fd, "level", 10));
    let amt_s = s(&fd, "amount", 6);
    let amount = (if amt_s.is_empty() { 0.0 } else { amt_s.parse::<f64>().unwrap_or(f64::NAN) }).floor();
    let unit = s(&fd, "unit", 10);
    let back = "/admin?tab=warnings";
    if !warn_scope_ok(&scope) { return go(back, "error", "Choisis le site ou une application."); }
    if jlen(&title) < 2 { return go(back, "error", "Écris le titre de l’avertissement."); }
    let Some(level) = level else { return go(back, "error", "Choisis une couleur.") };
    let now = Utc::now();
    let end = if unit == "forever" { now + Duration::days(36500) } else {
        if !amount.is_finite() || amount < 1.0 || amount > 1000.0 { return go(back, "error", "Durée invalide (1 à 1000)."); }
        let a = amount as i64;
        match unit.as_str() { "hours" => now + Duration::hours(a), "days" => now + Duration::days(a), "weeks" => now + Duration::days(7 * a), "months" => add_calendar(now, a), _ => return go(back, "error", "Unité de durée invalide.") }
    };
    let res = rest(&ctx, "/site_warnings", Opts { method: Some("POST"), body: Some(json!({ "scope": scope, "title": title, "description": description, "level": level, "starts_at": iso(now), "ends_at": iso(end), "created_by": admin.id })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &format!("Publication impossible : {}", rerr(&res))); }
    go(back, "ok", "Avertissement publié.")
}

pub async fn update_warning(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    let scope = s(&fd, "scope", 60);
    let title = s(&fd, "title", 120);
    let description = s(&fd, "description", 1000);
    let level = one_of(&WARN_LEVELS, &s(&fd, "level", 10));
    let ends_at = crate::format::paris_local_to_iso(&s(&fd, "ends_at", 40));
    let back = "/admin?tab=warnings";
    let (true, true, true, Some(level), Some(ends_at)) = (is_uuid(&id), warn_scope_ok(&scope), jlen(&title) >= 2, level, ends_at) else { return go(back, "error", "Titre, cible, couleur et date de fin sont obligatoires.") };
    let res = rest(&ctx, &format!("/site_warnings?id=eq.{id}"), Opts { method: Some("PATCH"), body: Some(json!({ "scope": scope, "title": title, "description": description, "level": level, "ends_at": ends_at })), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go(back, "error", &format!("Modification impossible : {}", rerr(&res))); }
    go(back, "ok", "Avertissement modifié.")
}

pub async fn delete_warning(Extension(ctx): Extension<Ctx>, Form(fd): Form<Fd>) -> Response {
    req!(require_admin(&ctx));
    let id = s(&fd, "id", 50);
    if !is_uuid(&id) { return go("/admin?tab=warnings", "error", "Requête invalide."); }
    let res = rest(&ctx, &format!("/site_warnings?id=eq.{id}"), Opts { method: Some("DELETE"), prefer: Some("return=minimal".into()), ..Default::default() }).await;
    if !res.ok { return go("/admin?tab=warnings", "error", &format!("Suppression impossible : {}", rerr(&res))); }
    go("/admin?tab=warnings", "ok", "Avertissement supprimé.")
}
