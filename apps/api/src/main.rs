mod auth;

use std::{env, net::SocketAddr};

use auth::{ApiError, ApiState, Auth0Authenticator, CurrentUser, require_user};
use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    middleware,
    routing::get,
};
use serde::{Deserialize, Serialize};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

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

    let auth0_domain = env::var("AUTH0_DOMAIN").unwrap_or_default();
    let auth0_audience = env::var("AUTH0_API_AUDIENCE").unwrap_or_default();
    let authenticator = match (
        auth0_domain.trim().is_empty(),
        auth0_audience.trim().is_empty(),
    ) {
        (true, true) => None,
        (false, false) => Some(
            Auth0Authenticator::connect(&auth0_domain, &auth0_audience)
                .await
                .map_err(std::io::Error::other)?,
        ),
        _ => return Err("AUTH0_DOMAIN and AUTH0_API_AUDIENCE must be set together".into()),
    };
    if authenticator.is_none() {
        tracing::warn!("Auth0 is not configured; protected API routes will return 503");
    }

    let state = ApiState {
        pool: pool.clone(),
        authenticator,
    };
    let protected_api = Router::new()
        .route("/me", get(current_user))
        .route("/portfolios", get(list_portfolios).post(create_portfolio))
        .route("/portfolios/{portfolio_id}", get(get_portfolio))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_user));

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(readiness))
        .nest("/api", protected_api)
        .with_state(state);

    let host = env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("API_PORT").unwrap_or_else(|_| "8080".to_owned());
    let address: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "Vestora API listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn readiness(State(state): State<ApiState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, "ready"),
        Err(error) => {
            tracing::error!(%error, "database readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

#[derive(Serialize)]
struct CurrentUserResponse {
    user_id: Uuid,
}

async fn current_user(Extension(user): Extension<CurrentUser>) -> Json<CurrentUserResponse> {
    Json(CurrentUserResponse { user_id: user.id })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatePortfolioRequest {
    name: String,
    reporting_currency: String,
}

async fn list_portfolios(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
) -> Result<Json<Vec<vestora_persistence::Portfolio>>, ApiError> {
    let portfolios = vestora_persistence::list_portfolios(&state.pool, user.id)
        .await
        .map_err(|error| {
            tracing::error!(%error, "could not list portfolios");
            ApiError::internal()
        })?;
    Ok(Json(portfolios))
}

async fn create_portfolio(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<CreatePortfolioRequest>,
) -> Result<(StatusCode, Json<vestora_persistence::Portfolio>), ApiError> {
    let name = input.name.trim();
    let currency = input.reporting_currency.trim().to_ascii_uppercase();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad_request());
    }
    if currency.len() != 3 || !currency.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err(ApiError::bad_request());
    }

    let portfolio = vestora_persistence::create_portfolio(&state.pool, user.id, name, &currency)
        .await
        .map_err(|error| {
            tracing::error!(%error, "could not create portfolio");
            ApiError::internal()
        })?;
    Ok((StatusCode::CREATED, Json(portfolio)))
}

async fn get_portfolio(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<vestora_persistence::Portfolio>, ApiError> {
    let portfolio = vestora_persistence::find_portfolio(&state.pool, user.id, portfolio_id)
        .await
        .map_err(|error| {
            tracing::error!(%error, "could not load portfolio");
            ApiError::internal()
        })?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(portfolio))
}
