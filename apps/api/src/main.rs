mod app;
mod auth;
mod market;
mod market_directory;
mod routes;
mod vietnam_directory;

use std::{env, net::SocketAddr};

use auth::{ApiState, Auth0Authenticator};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .json()
        .with_current_span(true)
        .with_span_list(true)
        .flatten_event(true)
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")),
        )
        .init();

    let database_url = env::var("DATABASE_URL")?;
    let pool = vestora_persistence::connect(&database_url).await?;
    vestora_persistence::migrate(&pool).await?;
    let authenticator = auth0_authenticator().await?;
    if authenticator.is_none() {
        tracing::warn!("Auth0 is not configured; protected API routes will return 503");
    }

    if env::var("MARKET_SYNC").as_deref() == Ok("true") {
        tokio::spawn(market::schedule(pool.clone()));
    }
    let state = ApiState {
        pool,
        authenticator,
    };
    let application = app::router(state);
    let host = env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("API_PORT").unwrap_or_else(|_| "8080".to_owned());
    let address: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "Vestora API listening");
    axum::serve(listener, application).await?;
    Ok(())
}

async fn auth0_authenticator() -> Result<Option<Auth0Authenticator>, Box<dyn std::error::Error>> {
    let domain = env::var("AUTH0_DOMAIN").unwrap_or_default();
    let audience = env::var("AUTH0_API_AUDIENCE").unwrap_or_default();
    match (domain.trim().is_empty(), audience.trim().is_empty()) {
        (true, true) => Ok(None),
        (false, false) => Ok(Some(Auth0Authenticator::connect(&domain, &audience).await?)),
        _ => Err("AUTH0_DOMAIN and AUTH0_API_AUDIENCE must be set together".into()),
    }
}
