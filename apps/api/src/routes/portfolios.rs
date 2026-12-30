use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::{ApiError, ApiState, CurrentUser};

#[derive(Serialize)]
pub struct CurrentUserResponse {
    pub user_id: Uuid,
}

pub async fn current_user(Extension(user): Extension<CurrentUser>) -> Json<CurrentUserResponse> {
    Json(CurrentUserResponse { user_id: user.id })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePortfolioRequest {
    name: String,
    reporting_currency: String,
}

pub async fn list_portfolios(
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

pub async fn create_portfolio(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<CreatePortfolioRequest>,
) -> Result<(StatusCode, Json<vestora_persistence::Portfolio>), ApiError> {
    let name = input.name.trim();
    let currency = input.reporting_currency.trim().to_ascii_uppercase();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad_request());
    }
    if currency != "USD" {
        return Err(ApiError::bad_request());
    }

    let portfolio = vestora_persistence::create_portfolio_with_limit(
        &state.pool,
        user.id,
        name,
        &currency,
        vestora_persistence::MAX_PORTFOLIOS_PER_USER,
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, "could not create portfolio");
        ApiError::internal()
    })?
    .ok_or_else(ApiError::portfolio_limit_reached)?;
    Ok((StatusCode::CREATED, Json(portfolio)))
}

pub async fn get_portfolio(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    axum::extract::Path(portfolio_id): axum::extract::Path<Uuid>,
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
