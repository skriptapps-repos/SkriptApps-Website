//! Variables d'environnement (mêmes noms et même nettoyage que src/lib/supabase.ts et src/middleware.ts)
use once_cell::sync::Lazy;

pub const SITE_VERSION: &str = "4.7";
pub const ACCESS_COOKIE: &str = "sb-access-token";
pub const REFRESH_COOKIE: &str = "sb-refresh-token";

fn unquote(s: &str) -> String {
    let t = s.trim();
    let t = t.strip_prefix(['"', '\'']).unwrap_or(t);
    let t = t.strip_suffix(['"', '\'']).unwrap_or(t);
    t.to_string()
}

/// Ne garde que l'origine (https://xxxx.supabase.co) : retire guillemets, espaces et tout chemin éventuel
pub fn clean_origin(raw: &str) -> String {
    let cleaned = unquote(raw);
    match cleaned.split_once("://") {
        Some((scheme, rest)) if !scheme.is_empty() && !rest.is_empty() => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            if host.is_empty() { String::new() } else { format!("{scheme}://{host}") }
        }
        _ => String::new(),
    }
}

/// Variables et secrets du Worker, mémorisés à la première requête.
pub static WORKER_ENV: once_cell::sync::OnceCell<worker::Env> = once_cell::sync::OnceCell::new();

pub fn env(name: &str) -> Option<String> {
    let env = WORKER_ENV.get()?;
    env.secret(name).map(|v| v.to_string()).or_else(|_| env.var(name).map(|v| v.to_string())).ok()
}

pub static SUPABASE_URL: Lazy<String> = Lazy::new(|| clean_origin(&env("NEXT_PUBLIC_SUPABASE_URL").unwrap_or_default()));
pub static SUPABASE_ANON_KEY: Lazy<String> = Lazy::new(|| unquote(&env("NEXT_PUBLIC_SUPABASE_ANON_KEY").unwrap_or_default()));

/// « production » côté Next.js (NODE_ENV) : sur Vercel, tout build déployé est en production
pub fn is_production() -> bool {
    env("VERCEL").is_some() || env("NODE_ENV").as_deref() == Some("production")
}

/// Équivalent de siteUrl() (src/lib/email.ts)
pub fn site_url() -> String {
    if let Some(e) = env("NEXT_PUBLIC_SITE_URL").filter(|s| !s.is_empty()) {
        return e.trim_end_matches('/').to_string();
    }
    match env("VERCEL_PROJECT_PRODUCTION_URL").filter(|s| !s.is_empty()) {
        Some(v) => format!("https://{v}"),
        None => "http://localhost:3000".to_string(),
    }
}

