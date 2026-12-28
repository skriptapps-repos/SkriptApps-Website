//! Port de src/lib/locks.ts
use crate::ctx::Ctx;
use crate::sb::{rest, Locks, Opts};

pub const LOCK_DEFS: [(&str, &str, &str); 10] = [
    ("lock_ideas", "Nouvelles idées", "Grise le formulaire « Proposer une idée » et refuse toute nouvelle idée (les votes restent possibles)."),
    ("lock_bugs_stable", "Rapports de bug (versions stables)", "Grise le formulaire de rapport de bug de la page publique « Signaler un bug » (versions stables)."),
    ("lock_bugs_beta", "Rapports de bug (versions bêta)", "Grise le formulaire de rapport de bug de la zone bêta."),
    ("lock_help", "Nouveaux sujets d’aide", "Grise le formulaire « Poser une question » du forum d’aide (les réponses aux sujets existants restent possibles)."),
    ("lock_signup", "Création de compte", "Grise le bouton « Créer mon compte » et ferme les inscriptions."),
    ("lock_login", "Connexion à un compte", "Grise le bouton Connexion. Les administrateurs peuvent toujours se connecter (via la page /login)."),
    ("lock_stable_dl", "Tous les téléchargements des versions stables", "Grise tous les boutons de téléchargement des versions stables (dernière version et anciennes versions). La zone bêta n’est pas concernée."),
    ("lock_beta_dl", "Téléchargement des versions bêta", "Grise les boutons de téléchargement de la zone bêta."),
    ("lock_old_dl", "Téléchargement des anciennes versions", "Grise les téléchargements de toutes les versions sauf la dernière."),
    ("lock_all_dl", "Tous les téléchargements", "Grise tous les boutons de téléchargement du site (stable, anciennes versions et bêta)."),
];

/// Restrictions propres à CHAQUE application (clé en base : `app:<slug>:<suffixe>`)
pub const APP_LOCK_DEFS: [(&str, &str, &str); 13] = [
    ("bugs_stable", "Rapports de bug (versions stables)", "Grise le formulaire de rapport de bug des versions stables de cette application."),
    ("bugs_beta", "Rapports de bug (versions bêta)", "Grise le formulaire de rapport de bug de la zone bêta de cette application."),
    ("ideas", "Nouvelles idées", "Refuse toute nouvelle idée de la boîte à idées pour cette application (les votes restent possibles)."),
    ("dl_stable", "Tous les téléchargements stables", "Grise les téléchargements de la dernière version et des anciennes versions stables de cette application."),
    ("dl_old", "Anciennes versions", "Grise uniquement les téléchargements des anciennes versions de cette application."),
    ("dl_beta", "Téléchargements bêta", "Grise les téléchargements de la zone bêta de cette application."),
    ("dl_all", "Tous les téléchargements", "Grise tous les téléchargements de cette application (stable, anciennes versions et bêta)."),
    // fonctionnalités internes, lues par l'application via GET /api/app/status/:slug
    ("feat_ai", "Logiciel : Assistant IA", "Désactive l’assistant IA, la génération de caches et les QCM IA dans l’application."),
    ("feat_sync", "Logiciel : Synchronisation et partage amis", "Désactive l’envoi entre appareils et le partage de cours entre amis dans l’application."),
    ("feat_audio", "Logiciel : Synthèse et dictée vocale", "Désactive la lecture vocale et la dictée dans l’application."),
    ("feat_drawing", "Logiciel : Dessin et formes", "Désactive les outils de dessin et d’insertion de formes dans l’application."),
    ("feat_notifications", "Logiciel : Centre de notifications", "Bloque l’accès au centre de notifications dans l’application."),
    ("feat_export", "Logiciel : Exportation de fichiers", "Désactive l’export PDF, Word et Pack Cours dans l’application."),
];

pub fn app_lock_key(slug: &str, k: &str) -> String { format!("app:{slug}:{k}") }

/// Fonctionnalités de Skript Draft, une par une (le même catalogue que celui de l'application)
#[derive(serde::Deserialize)]
pub struct Feature { pub id: String, pub nom: String, #[serde(default)] pub fixe: Option<String> }
#[derive(serde::Deserialize)]
pub struct FeatureCat { pub id: String, pub chemin: Vec<String>, pub features: Vec<Feature> }
#[derive(serde::Deserialize)]
pub struct Catalog { pub version: String, pub categories: Vec<FeatureCat> }

pub static DRAFT_CATALOG: once_cell::sync::Lazy<Catalog> = once_cell::sync::Lazy::new(|| serde_json::from_str(include_str!("../data/draft-features.json")).expect("data/draft-features.json"));
pub const FEATURE_APP: &str = "skript-draft";
pub fn feature_key(id: &str) -> String { app_lock_key(FEATURE_APP, &format!("feat_x-{id}")) }
/// Clés des fonctionnalités actuellement bloquées (lues à part : elles peuvent être très nombreuses)
pub const FEATURE_LOCKS_QUERY: &str = "/site_settings?select=key&enabled=eq.true&key=like.app:skript-draft:feat_x-*&limit=1000";

/// Restrictions effectives pour une application : les restrictions globales du site + celles de l'application
#[derive(Clone, Copy, Debug, Default)]
pub struct AppLocks { pub bugs_stable: bool, pub bugs_beta: bool, pub ideas: bool, pub dl_stable: bool, pub dl_old: bool, pub dl_beta: bool }

async fn lock_keys(ctx: &Ctx) -> Vec<String> {
    if let Some(k) = ctx.with(|i| i.lock_keys.clone()) { return k; }
    let r = rest(ctx, "/site_settings?select=key,enabled&enabled=eq.true&key=not.like.*:feat_x-*&limit=1000", Opts::anon()).await;
    let mut on: Vec<String> = vec![];
    if let Some(serde_json::Value::Array(a)) = &r.data {
        for x in a { if x.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false) { if let Some(k) = x.get("key").and_then(|k| k.as_str()) { on.push(k.to_string()); } } }
    }
    ctx.with(|i| i.lock_keys = Some(on.clone()));
    on
}

pub async fn get_locks(ctx: &Ctx) -> Locks {
    if let Some(l) = ctx.with(|i| i.locks) { return l; }
    let on = lock_keys(ctx).await;
    let has = |k: &str| on.iter().any(|x| x == k);
    let l = Locks {
        ideas: has("lock_ideas"), bugs_stable: has("lock_bugs_stable"), bugs_beta: has("lock_bugs_beta"), help: has("lock_help"), signup: has("lock_signup"), login: has("lock_login"),
        stable_dl: has("lock_stable_dl") || has("lock_all_dl"),
        beta_dl: has("lock_beta_dl") || has("lock_all_dl"), old_dl: has("lock_old_dl") || has("lock_stable_dl") || has("lock_all_dl"), all_dl: has("lock_all_dl"),
    };
    ctx.with(|i| i.locks = Some(l));
    l
}

pub async fn get_app_locks(ctx: &Ctx, slug: &str) -> AppLocks {
    let g = get_locks(ctx).await;
    let on = lock_keys(ctx).await;
    let has = |k: &str| { let key = app_lock_key(slug, k); on.iter().any(|x| *x == key) };
    let all = has("dl_all");
    AppLocks {
        bugs_stable: g.bugs_stable || has("bugs_stable"),
        bugs_beta: g.bugs_beta || has("bugs_beta"),
        ideas: g.ideas || has("ideas"),
        dl_stable: g.stable_dl || all || has("dl_stable"),
        dl_old: g.old_dl || all || has("dl_stable") || has("dl_old"),
        dl_beta: g.beta_dl || all || has("dl_beta"),
    }
}

/// Clés actuellement bloquées (pour pré-cocher les cases du panel admin)
pub async fn blocked_keys(ctx: &Ctx) -> Vec<String> { lock_keys(ctx).await }
