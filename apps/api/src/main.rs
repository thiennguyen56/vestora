use std::{env, net::SocketAddr};

use axum::{Router, http::StatusCode, routing::get};
use sqlx::PgPool;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url = env::var("DATABASE_URL")?;
    let pool = vestora_persistence::connect(&database_url).await?;
    vestora_persistence::migrate(&pool).await?;

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(readiness))
        .with_state(pool);

    let host = env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("API_PORT").unwrap_or_else(|_| "8080".to_owned());
    let address: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "Vestora API listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn readiness(pool: axum::extract::State<PgPool>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&*pool).await {
        Ok(_) => (StatusCode::OK, "ready"),
        Err(error) => {
            tracing::error!(%error, "database readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}
