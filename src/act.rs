//! Port de src/lib/act.ts : utilitaires partagés par les actions (redirections, validations, droits)
use crate::ctx::Ctx;
use crate::format::{enc, fmt_date_time, ms, now_ms};
use crate::sb::{get_current_profile, Profile};
use axum::response::{IntoResponse, Redirect, Response};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// redirect(`${base}${sep}${kind}=${message}#${hash}`) — kind : "ok" | "error"
pub fn go(path: &str, kind: &str, message: &str) -> Response {
    let mut it = path.splitn(3, '#');
    let base = it.next().unwrap_or("");
    let hash = it.next();
    let sep = if base.contains('?') { "&" } else { "?" };
    let url = format!("{base}{sep}{kind}={}{}", enc(message), hash.map(|h| format!("#{h}")).unwrap_or_default());
    Redirect::to(&url).into_response()
}
pub fn redirect(path: &str) -> Response { Redirect::to(path).into_response() }

/// Champ de formulaire : trim puis troncature à `max` caractères (str() de act.ts)
pub fn str_field(fd: &HashMap<String, String>, key: &str, max: usize) -> String {
    fd.get(key).map(|s| s.trim().chars().take(max).collect()).unwrap_or_default()
}

pub fn is_uuid(v: &str) -> bool {
    let p: Vec<&str> = v.split('-').collect();
    p.len() == 5 && [8, 4, 4, 4, 12].iter().zip(p.iter()).all(|(n, s)| s.len() == *n && s.chars().all(|c| c.is_ascii_hexdigit()))
}
pub fn one_of<'a>(list: &[&'a str], value: &str) -> Option<&'a str> { list.iter().copied().find(|v| *v == value) }
pub fn is_http_url(v: &str) -> bool {
    match v.split_once("://") { Some((s, rest)) => (s == "https" || s == "http") && !rest.is_empty() && !rest.starts_with(['/', '?', '#']), None => false }
}
/// Chemin interne sûr pour une redirection
pub fn safe_path(v: &str, fallback: &str) -> String {
    if v.starts_with('/') && !v.starts_with("//") { v.to_string() } else { fallback.to_string() }
}
pub fn slugify(v: &str) -> String {
    let s: String = v.nfd().filter(|c| !('\u{0300}'..='\u{036f}').contains(c)).collect::<String>().to_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() { out.push(c); dash = false; } else if !dash { out.push('-'); dash = true; }
    }
    out.trim_matches('-').chars().take(80).collect()
}

pub const USERNAME_MSG: &str = "Le pseudo doit faire 3 à 24 caractères : lettres, chiffres, point, tiret ou underscore (sans espace).";
pub fn username_ok(v: &str) -> bool {
    let n = v.chars().count();
    (3..=24).contains(&n) && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn is_banned(p: Option<&Profile>) -> bool {
    match p { None => false, Some(p) => p.ban_permanent || p.banned_until.as_deref().map(|b| !b.is_empty() && ms(b) > now_ms()).unwrap_or(false) }
}
pub fn ban_message(p: &Profile) -> String {
    let until = if p.ban_permanent { "définitivement".to_string() } else { format!("jusqu’au {}", fmt_date_time(p.banned_until.as_deref())) };
    let reason = p.ban_reason.as_deref().filter(|r| !r.is_empty()).map(|r| format!(" Motif : {r}")).unwrap_or_default();
    format!("Ton compte est suspendu {until}.{reason}")
}

pub async fn require_profile(ctx: &Ctx) -> Result<Profile, Response> {
    match get_current_profile(ctx).await {
        None => Err(go("/login", "error", "Connecte-toi pour continuer.")),
        Some(p) if is_banned(Some(&p)) => Err(go("/dashboard", "error", &ban_message(&p))),
        Some(p) => Ok(p),
    }
}
pub async fn require_staff(ctx: &Ctx) -> Result<Profile, Response> {
    let p = require_profile(ctx).await?;
    if p.role != "admin" && p.role != "moderator" { return Err(redirect("/dashboard")); }
    Ok(p)
}
pub async fn require_admin(ctx: &Ctx) -> Result<Profile, Response> {
    let p = require_profile(ctx).await?;
    if p.role != "admin" { return Err(redirect("/dashboard")); }
    Ok(p)
}
pub fn mail_warning(ok: bool, error: &str) -> &'static str {
    if ok { "" } else if error.contains("403") || error.to_lowercase().contains("verify a domain") { " (e-mail non envoyé : domaine non vérifié chez Resend)" } else { " (e-mail non envoyé)" }
}

pub fn email_ok(v: &str) -> bool {
    // /^[^\s@]+@[^\s@]+\.[^\s@]+$/
    let Some((a, b)) = v.split_once('@') else { return false };
    let bad = |s: &str| s.is_empty() || s.chars().any(|c| c.is_whitespace() || c == '@');
    if bad(a) || b.contains('@') { return false; }
    match b.rfind('.') { Some(i) => i > 0 && i + 1 < b.len() && !bad(&b[..i]) && !bad(&b[i + 1..]), None => false }
}

/// Droits sur un compte cible (voir src/lib/act.ts) : retourne un message de refus ou None
pub async fn check_can_manage(ctx: &Ctx, actor: &Profile, target_id: &str, kind: &str) -> Option<String> {
    use crate::badges::PROTECTED_BADGES;
    use crate::sb::{rest, Opts};
    if target_id == actor.id { return if kind == "edit" { None } else { Some("Tu ne peux pas effectuer cette action sur ton propre compte.".into()) }; }
    let (t, grants, mine) = tokio::join!(
        rest(ctx, &format!("/profiles?id=eq.{target_id}&select=role,badge_title"), Opts::default()),
        rest(ctx, &format!("/user_badges?user_id=eq.{target_id}&status=eq.granted&select=badge_id"), Opts::default()),
        rest(ctx, &format!("/user_badges?user_id=eq.{}&status=eq.granted&badge_id=eq.founder&select=badge_id", actor.id), Opts::default()),
    );
    let Some(target) = t.first::<Profile>() else { return Some("Compte introuvable.".into()) };
    if target.role == "admin" { return Some("Le compte d’un autre administrateur ne peut pas être modifié depuis le panneau : chacun gère son propre compte.".into()); }
    if kind == "edit" { return None; }
    let grants_v = grants.rows::<serde_json::Value>();
    let protected_target = PROTECTED_BADGES.contains(&target.badge_title.as_deref().unwrap_or(""))
        || grants_v.iter().any(|g| matches!(g.get("badge_id").and_then(|v| v.as_str()), Some("founder") | Some("cofounder")));
    if protected_target && mine.rows::<serde_json::Value>().is_empty() {
        return Some("Ce compte est protégé (badge Administrateur, Fondateur ou Co-fondateur) : seul un fondateur peut le modifier.".into());
    }
    None
}

