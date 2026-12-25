//! Points d'entrée Cloudflare Workers : requêtes HTTP et tâche planifiée.
use crate::config::WORKER_ENV;
use axum::body::Body;
use tower::Service;
use worker::*;

#[event(fetch)]
async fn fetch(req: HttpRequest, env: Env, _ctx: Context) -> Result<axum::http::Response<Body>> {
    let _ = WORKER_ENV.set(env);
    Ok(crate::router().call(req.map(Body::new)).await?)
}

/// Remplace le cron Vercel : garde le projet Supabase actif.
#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    let _ = WORKER_ENV.set(env);
    let secret = crate::config::env("CRON_SECRET").unwrap_or_default();
    let req = axum::http::Request::builder().uri("/api/keep-alive").header("authorization", format!("Bearer {secret}")).body(Body::empty());
    if let Ok(req) = req {
        match crate::router().call(req).await {
            Ok(res) if res.status().is_success() => console_log!("keep-alive : ok"),
            _ => console_error!("keep-alive : échec"),
        }
    }
}

