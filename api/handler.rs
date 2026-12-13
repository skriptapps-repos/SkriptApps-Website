//! Point d'entrée unique Vercel (vercel-rust + vercel_runtime 1.x) : pont vers le routeur Axum de la bibliothèque `skript`.
use axum::body::{to_bytes, Body as AxBody};
use axum::Router;
use std::sync::OnceLock;
use tower::ServiceExt;
use vercel_runtime::{run, Body, Error, Request, Response};

static ROUTER: OnceLock<Router> = OnceLock::new();

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(handler).await
}

pub async fn handler(req: Request) -> Result<Response<Body>, Error> {
    let router = ROUTER.get_or_init(skript::router).clone();

    // Requête Vercel → requête Axum (conversion octet par octet : évite tout conflit de version du crate `http`)
    let bytes: Vec<u8> = match req.body() {
        Body::Empty => Vec::new(),
        Body::Text(t) => t.clone().into_bytes(),
        Body::Binary(b) => b.clone(),
    };
    let mut builder = axum::http::Request::builder().method(req.method().as_str()).uri(req.uri().to_string());
    for (name, value) in req.headers().iter() {
        builder = builder.header(name.as_str(), value.as_bytes());
    }
    let ax_req = builder.body(AxBody::from(bytes))?;

    let ax_res = router.oneshot(ax_req).await.map_err(|e| -> Error { format!("{e:?}").into() })?;

    // Réponse Axum → réponse Vercel
    let (parts, body) = ax_res.into_parts();
    let out = to_bytes(body, usize::MAX).await?;
    let mut res = Response::builder().status(parts.status.as_u16());
    for (name, value) in parts.headers.iter() {
        res = res.header(name.as_str(), value.as_bytes());
    }
    let body = match String::from_utf8(out.to_vec()) {
        Ok(t) => Body::Text(t),
        Err(e) => Body::Binary(e.into_bytes()),
    };
    Ok(res.body(body)?)
}
