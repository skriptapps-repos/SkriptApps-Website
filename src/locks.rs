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

pub async fn get_locks(ctx: &Ctx) -> Locks {
    if let Some(l) = ctx.with(|i| i.locks) { return l; }
    let r = rest(ctx, "/site_settings?select=key,enabled", Opts::anon()).await;
    let mut on: Vec<String> = vec![];
    if let Some(serde_json::Value::Array(a)) = &r.data {
        for x in a { if x.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false) { if let Some(k) = x.get("key").and_then(|k| k.as_str()) { on.push(k.to_string()); } } }
    }
    let has = |k: &str| on.iter().any(|x| x == k);
    let l = Locks {
        ideas: has("lock_ideas"), bugs_stable: has("lock_bugs_stable"), bugs_beta: has("lock_bugs_beta"), help: has("lock_help"), signup: has("lock_signup"), login: has("lock_login"),
        stable_dl: has("lock_stable_dl") || has("lock_all_dl"),
        beta_dl: has("lock_beta_dl") || has("lock_all_dl"), old_dl: has("lock_old_dl") || has("lock_stable_dl") || has("lock_all_dl"), all_dl: has("lock_all_dl"),
    };
    ctx.with(|i| i.locks = Some(l));
    l
}
