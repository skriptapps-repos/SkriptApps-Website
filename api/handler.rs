use tower::ServiceBuilder;
use vercel_runtime::axum::VercelLayer;
use vercel_runtime::{run, Error};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let app = ServiceBuilder::new().layer(VercelLayer::new()).service(skript::router());
    run(app).await
}
