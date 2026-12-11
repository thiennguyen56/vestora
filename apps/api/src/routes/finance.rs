use std::str::FromStr;

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use vestora_domain::{
    CashMovement, CashMovementKind, Currency, Trade, TradeSide, apply_cash_movement,
    apply_currency_transfer, apply_split, apply_trade, apply_transfer, reverse_journal,
};
use vestora_persistence::{
    ActivityStart, ActivityTransaction, FinanceError, JournalDraft, TransactionFx,
    TransactionValues,
};

use crate::auth::{ApiError, ApiState, CurrentUser};

pub fn router() -> Router<ApiState> {
    Router::new()
        .route("/accounts", get(list_accounts).post(create_account))
        .route("/assets", get(list_assets).post(create_asset))
        .route("/transactions", axum::routing::post(create_transaction))
        .route("/positions", get(list_positions))
        .route("/cash-balances", get(list_cash_balances))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateAccountRequest {
    name: String,
    account_type: String,
    default_currency: String,
}

async fn create_account(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
    Json(input): Json<CreateAccountRequest>,
) -> Result<(StatusCode, Json<vestora_persistence::Account>), ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let name = valid_name(&input.name, 100)?;
    if !["brokerage", "retirement", "bank", "cash", "other"].contains(&input.account_type.as_str())
    {
        return Err(ApiError::bad_request());
    }
    let currency = Currency::new(input.default_currency).map_err(|_| ApiError::bad_request())?;
    let account = vestora_persistence::create_account(
        &state.pool,
        portfolio_id,
        name,
        &input.account_type,
        currency.code(),
    )
    .await
    .map_err(ApiError::from_database)?;
    Ok((StatusCode::CREATED, Json(account)))
}

async fn list_accounts(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<vestora_persistence::Account>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let accounts = vestora_persistence::list_accounts(&state.pool, portfolio_id)
        .await
        .map_err(ApiError::from_database)?;
    Ok(Json(accounts))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateAssetRequest {
    symbol: String,
    name: String,
    asset_type: String,
    quote_currency: String,
}

async fn create_asset(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
    Json(input): Json<CreateAssetRequest>,
) -> Result<(StatusCode, Json<vestora_persistence::Asset>), ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let symbol = input.symbol.trim();
    if symbol.is_empty() || symbol.chars().count() > 32 {
        return Err(ApiError::bad_request());
    }
    let name = valid_name(&input.name, 100)?;
    if !["equity", "fund", "bond", "crypto", "commodity", "other"]
        .contains(&input.asset_type.as_str())
    {
        return Err(ApiError::bad_request());
    }
    let currency = Currency::new(input.quote_currency).map_err(|_| ApiError::bad_request())?;
    let asset = vestora_persistence::create_asset(
        &state.pool,
        portfolio_id,
        symbol,
        name,
        &input.asset_type,
        currency.code(),
    )
    .await
    .map_err(ApiError::from_database)?;
    Ok((StatusCode::CREATED, Json(asset)))
}

async fn list_assets(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<vestora_persistence::Asset>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let assets = vestora_persistence::list_assets(&state.pool, portfolio_id)
        .await
        .map_err(ApiError::from_database)?;
    Ok(Json(assets))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PostTransactionRequest {
    idempotency_key: String,
    activity_date: NaiveDate,
    activity: ActivityRequest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ActivityRequest {
    Trade {
        account_id: Uuid,
        asset_id: Uuid,
        side: TradeSideRequest,
        quantity: String,
        unit_price: String,
        fees: String,
        currency: String,
        fx: FxRequest,
    },
    CashMovement {
        account_id: Uuid,
        direction: CashDirection,
        amount: String,
        currency: String,
        fx: FxRequest,
    },
    CashTransfer {
        source_account_id: Uuid,
        destination_account_id: Uuid,
        amount: String,
        currency: String,
        fx: FxRequest,
    },
    CurrencyTransfer {
        source_account_id: Uuid,
        destination_account_id: Uuid,
        source_amount: String,
        source_currency: String,
        source_fx: FxRequest,
        destination_amount: String,
        destination_currency: String,
        destination_fx: FxRequest,
    },
    AssetTransfer {
        source_account_id: Uuid,
        destination_account_id: Uuid,
        asset_id: Uuid,
        quantity: String,
    },
    Split {
        account_id: Uuid,
        asset_id: Uuid,
        factor: String,
    },
    Reversal {
        transaction_id: Uuid,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TradeSideRequest {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CashDirection {
    Deposit,
    Withdrawal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FxRequest {
    rate: String,
    source: String,
    observed_at: NaiveDate,
}

#[derive(Serialize)]
struct PostedTransactionResponse {
    transaction_id: Uuid,
    replayed: bool,
}

async fn create_transaction(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
    Json(input): Json<PostTransactionRequest>,
) -> Result<(StatusCode, Json<PostedTransactionResponse>), ApiError> {
    let portfolio = owned_portfolio(&state, user.id, portfolio_id).await?;
    if input.idempotency_key.trim().is_empty() || input.idempotency_key.len() > 200 {
        return Err(ApiError::bad_request());
    }

    let request_data = serde_json::to_value(&input).map_err(|_| ApiError::bad_request())?;
    let request_bytes = serde_json::to_vec(&input).map_err(|_| ApiError::bad_request())?;
    let request_hash = Sha256::digest(request_bytes).to_vec();
    let (account_ids, reversal_source) =
        activity_accounts(&state, portfolio_id, &input.activity).await?;
    let mut activity = match vestora_persistence::begin_activity(
        &state.pool,
        portfolio_id,
        &account_ids,
        &input.idempotency_key,
        &request_hash,
    )
    .await
    .map_err(ApiError::from_finance)?
    {
        ActivityStart::Replay(existing) => {
            return Ok((
                StatusCode::OK,
                Json(PostedTransactionResponse {
                    transaction_id: existing.id,
                    replayed: true,
                }),
            ));
        }
        ActivityStart::Locked(activity) => activity,
    };

    let mut fx = Vec::new();
    let (account_id, asset_id, transaction_type, lines, reverses_transaction_id, values) =
        match &input.activity {
            ActivityRequest::Trade {
                account_id,
                asset_id,
                side,
                quantity,
                unit_price,
                fees,
                currency,
                fx: fx_input,
            } => {
                check_asset_date(&mut activity, *account_id, *asset_id, input.activity_date)
                    .await?;
                let trade_currency = parse_currency(currency)?;
                let reporting_currency = parse_currency(&portfolio.reporting_currency)?;
                let quote_currency = activity
                    .asset_quote_currency(*asset_id)
                    .await
                    .map_err(ApiError::from_finance)?
                    .ok_or_else(ApiError::not_found)?;
                if quote_currency != trade_currency.code() {
                    return Err(ApiError::bad_request());
                }
                fx.push(make_fx_record(currency, fx_input, input.activity_date)?);
                let posting = apply_trade(
                    *account_id,
                    *asset_id,
                    &activity
                        .position(*account_id, *asset_id)
                        .await
                        .map_err(ApiError::from_finance)?,
                    &Trade {
                        side: match side {
                            TradeSideRequest::Buy => TradeSide::Buy,
                            TradeSideRequest::Sell => TradeSide::Sell,
                        },
                        quantity: decimal(quantity)?,
                        unit_price: decimal(unit_price)?,
                        fees: decimal(fees)?,
                        currency: trade_currency,
                        fx_rate_to_reporting: decimal(&fx_input.rate)?,
                    },
                    &reporting_currency,
                )
                .map_err(|_| ApiError::bad_request())?;
                let values = TransactionValues {
                    quantity: Some(decimal(quantity)?),
                    unit_price: Some(decimal(unit_price)?),
                    fees: Some(decimal(fees)?),
                    currency: Some(currency.to_owned()),
                    ..TransactionValues::default()
                };
                (
                    *account_id,
                    Some(*asset_id),
                    side.as_str(),
                    posting.lines,
                    None,
                    values,
                )
            }
            ActivityRequest::CashMovement {
                account_id,
                direction,
                amount,
                currency,
                fx: fx_input,
            } => {
                let movement_currency = parse_currency(currency)?;
                let reporting_currency = parse_currency(&portfolio.reporting_currency)?;
                fx.push(make_fx_record(currency, fx_input, input.activity_date)?);
                let posting = apply_cash_movement(
                    *account_id,
                    &CashMovement {
                        kind: match direction {
                            CashDirection::Deposit => CashMovementKind::Deposit,
                            CashDirection::Withdrawal => CashMovementKind::Withdrawal,
                        },
                        amount: decimal(amount)?,
                        currency: movement_currency,
                        fx_rate_to_reporting: decimal(&fx_input.rate)?,
                    },
                    &reporting_currency,
                )
                .map_err(|_| ApiError::bad_request())?;
                let kind = match direction {
                    CashDirection::Deposit => "deposit",
                    CashDirection::Withdrawal => "withdrawal",
                };
                (
                    *account_id,
                    None,
                    kind,
                    posting.lines,
                    None,
                    TransactionValues {
                        amount: Some(decimal(amount)?),
                        currency: Some(currency.to_owned()),
                        ..TransactionValues::default()
                    },
                )
            }
            ActivityRequest::CashTransfer {
                source_account_id,
                destination_account_id,
                amount,
                currency,
                fx: fx_input,
            } => {
                if source_account_id == destination_account_id {
                    return Err(ApiError::bad_request());
                }
                let transfer_currency = parse_currency(currency)?;
                let reporting_currency = parse_currency(&portfolio.reporting_currency)?;
                let amount = decimal(amount)?;
                let rate = decimal(&fx_input.rate)?;
                fx.push(make_fx_record(currency, fx_input, input.activity_date)?);
                let posting = apply_currency_transfer(
                    *source_account_id,
                    amount,
                    transfer_currency.clone(),
                    rate,
                    *destination_account_id,
                    amount,
                    transfer_currency,
                    rate,
                    &reporting_currency,
                )
                .map_err(|_| ApiError::bad_request())?;
                (
                    *source_account_id,
                    None,
                    "cash_transfer",
                    posting.lines,
                    None,
                    TransactionValues {
                        amount: Some(amount),
                        destination_amount: Some(amount),
                        currency: Some(currency.to_owned()),
                        destination_currency: Some(currency.to_owned()),
                        ..TransactionValues::default()
                    },
                )
            }
            ActivityRequest::CurrencyTransfer {
                source_account_id,
                destination_account_id,
                source_amount,
                source_currency,
                source_fx,
                destination_amount,
                destination_currency,
                destination_fx,
            } => {
                if source_account_id == destination_account_id {
                    return Err(ApiError::bad_request());
                }
                let source_currency = parse_currency(source_currency)?;
                let destination_currency = parse_currency(destination_currency)?;
                let reporting_currency = parse_currency(&portfolio.reporting_currency)?;
                fx.push(make_fx_record(
                    source_currency.code(),
                    source_fx,
                    input.activity_date,
                )?);
                fx.push(make_fx_record(
                    destination_currency.code(),
                    destination_fx,
                    input.activity_date,
                )?);
                let source_amount_value = decimal(source_amount)?;
                let destination_amount_value = decimal(destination_amount)?;
                let source_currency_code = source_currency.code().to_owned();
                let destination_currency_code = destination_currency.code().to_owned();
                let posting = apply_currency_transfer(
                    *source_account_id,
                    source_amount_value,
                    source_currency,
                    decimal(&source_fx.rate)?,
                    *destination_account_id,
                    destination_amount_value,
                    destination_currency,
                    decimal(&destination_fx.rate)?,
                    &reporting_currency,
                )
                .map_err(|_| ApiError::bad_request())?;
                (
                    *source_account_id,
                    None,
                    "currency_transfer",
                    posting.lines,
                    None,
                    TransactionValues {
                        amount: Some(source_amount_value),
                        destination_amount: Some(destination_amount_value),
                        currency: Some(source_currency_code),
                        destination_currency: Some(destination_currency_code),
                        ..TransactionValues::default()
                    },
                )
            }
            ActivityRequest::AssetTransfer {
                source_account_id,
                destination_account_id,
                asset_id,
                quantity,
            } => {
                if source_account_id == destination_account_id {
                    return Err(ApiError::bad_request());
                }
                check_asset_date(
                    &mut activity,
                    *source_account_id,
                    *asset_id,
                    input.activity_date,
                )
                .await?;
                check_asset_date(
                    &mut activity,
                    *destination_account_id,
                    *asset_id,
                    input.activity_date,
                )
                .await?;
                let quantity = decimal(quantity)?;
                let posting = apply_transfer(
                    *source_account_id,
                    *destination_account_id,
                    *asset_id,
                    &activity
                        .position(*source_account_id, *asset_id)
                        .await
                        .map_err(ApiError::from_finance)?,
                    &activity
                        .position(*destination_account_id, *asset_id)
                        .await
                        .map_err(ApiError::from_finance)?,
                    quantity,
                    &parse_currency(&portfolio.reporting_currency)?,
                )
                .map_err(|_| ApiError::bad_request())?;
                (
                    *source_account_id,
                    Some(*asset_id),
                    "asset_transfer",
                    posting.lines,
                    None,
                    TransactionValues {
                        quantity: Some(quantity),
                        ..TransactionValues::default()
                    },
                )
            }
            ActivityRequest::Split {
                account_id,
                asset_id,
                factor,
            } => {
                check_asset_date(&mut activity, *account_id, *asset_id, input.activity_date)
                    .await?;
                let factor = decimal(factor)?;
                let posting = apply_split(
                    *account_id,
                    *asset_id,
                    &activity
                        .position(*account_id, *asset_id)
                        .await
                        .map_err(ApiError::from_finance)?,
                    factor,
                    &parse_currency(&portfolio.reporting_currency)?,
                )
                .map_err(|_| ApiError::bad_request())?;
                (
                    *account_id,
                    Some(*asset_id),
                    "split",
                    posting.lines,
                    None,
                    TransactionValues {
                        split_factor: Some(factor),
                        ..TransactionValues::default()
                    },
                )
            }
            ActivityRequest::Reversal { transaction_id } => {
                let source = reversal_source.ok_or_else(ApiError::not_found)?;
                if source.id != *transaction_id || input.activity_date < source.activity_date {
                    return Err(ApiError::bad_request());
                }
                if !vestora_persistence::reversal_is_latest(&state.pool, source.id)
                    .await
                    .map_err(ApiError::from_database)?
                {
                    return Err(ApiError::from_finance(FinanceError::ReversalUnavailable));
                }
                (
                    source.account_id,
                    source.asset_id,
                    "reversal",
                    reverse_journal(&source.lines).map_err(|_| ApiError::bad_request())?,
                    Some(source.id),
                    TransactionValues::default(),
                )
            }
        };

    let transaction = activity
        .post_journal(JournalDraft {
            portfolio_id,
            account_id,
            asset_id,
            transaction_type: transaction_type.to_owned(),
            activity_date: input.activity_date,
            idempotency_key: input.idempotency_key,
            request_hash,
            request_data,
            reverses_transaction_id,
            reporting_currency: portfolio.reporting_currency,
            values,
            fx,
            lines,
        })
        .await
        .map_err(ApiError::from_finance)?;
    let status = if transaction.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(PostedTransactionResponse {
            transaction_id: transaction.id,
            replayed: transaction.replayed,
        }),
    ))
}

impl TradeSideRequest {
    fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }
}

async fn activity_accounts(
    state: &ApiState,
    portfolio_id: Uuid,
    activity: &ActivityRequest,
) -> Result<(Vec<Uuid>, Option<vestora_persistence::ReversalSource>), ApiError> {
    let (account_ids, reversal_id) = match activity {
        ActivityRequest::Trade { account_id, .. }
        | ActivityRequest::CashMovement { account_id, .. }
        | ActivityRequest::Split { account_id, .. } => (vec![*account_id], None),
        ActivityRequest::CashTransfer {
            source_account_id,
            destination_account_id,
            ..
        }
        | ActivityRequest::CurrencyTransfer {
            source_account_id,
            destination_account_id,
            ..
        }
        | ActivityRequest::AssetTransfer {
            source_account_id,
            destination_account_id,
            ..
        } => (vec![*source_account_id, *destination_account_id], None),
        ActivityRequest::Reversal { transaction_id } => {
            let source = vestora_persistence::load_reversal_source(
                &state.pool,
                portfolio_id,
                *transaction_id,
            )
            .await
            .map_err(ApiError::from_database)?
            .ok_or_else(ApiError::not_found)?;
            let accounts = source.lines.iter().map(|line| line.account_id).collect();
            (accounts, Some(source))
        }
    };
    Ok((account_ids, reversal_id))
}

async fn check_asset_date(
    activity: &mut ActivityTransaction<'_>,
    account_id: Uuid,
    asset_id: Uuid,
    date: NaiveDate,
) -> Result<(), ApiError> {
    if activity
        .asset_quote_currency(asset_id)
        .await
        .map_err(ApiError::from_finance)?
        .is_none()
    {
        return Err(ApiError::not_found());
    }
    if activity
        .latest_asset_activity_date(account_id, asset_id)
        .await
        .map_err(ApiError::from_finance)?
        .is_some_and(|latest| date < latest)
    {
        return Err(ApiError::from_finance(FinanceError::ActivityOutOfOrder));
    }
    Ok(())
}

async fn list_positions(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<PositionResponse>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let positions = vestora_persistence::list_positions(&state.pool, portfolio_id)
        .await
        .map_err(ApiError::from_database)?
        .into_iter()
        .map(|position| PositionResponse {
            account_id: position.account_id,
            account_name: position.account_name,
            asset_id: position.asset_id,
            symbol: position.symbol,
            quantity: position.quantity.to_string(),
            cost_basis: position.cost_basis.to_string(),
        })
        .collect();
    Ok(Json(positions))
}

#[derive(Serialize)]
struct PositionResponse {
    account_id: Uuid,
    account_name: String,
    asset_id: Uuid,
    symbol: String,
    quantity: String,
    cost_basis: String,
}

async fn list_cash_balances(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<CashBalanceResponse>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let balances = vestora_persistence::list_cash_balances(&state.pool, portfolio_id)
        .await
        .map_err(ApiError::from_database)?
        .into_iter()
        .map(|balance| CashBalanceResponse {
            account_id: balance.account_id,
            account_name: balance.account_name,
            currency: balance.currency,
            amount: balance.amount.to_string(),
        })
        .collect();
    Ok(Json(balances))
}

#[derive(Serialize)]
struct CashBalanceResponse {
    account_id: Uuid,
    account_name: String,
    currency: String,
    amount: String,
}

async fn owned_portfolio(
    state: &ApiState,
    user_id: Uuid,
    portfolio_id: Uuid,
) -> Result<vestora_persistence::Portfolio, ApiError> {
    vestora_persistence::find_portfolio(&state.pool, user_id, portfolio_id)
        .await
        .map_err(ApiError::from_database)?
        .ok_or_else(ApiError::not_found)
}

fn valid_name(name: &str, max_length: usize) -> Result<&str, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > max_length {
        return Err(ApiError::bad_request());
    }
    Ok(name)
}

fn decimal(value: &str) -> Result<Decimal, ApiError> {
    Decimal::from_str(value).map_err(|_| ApiError::bad_request())
}

fn parse_currency(value: &str) -> Result<Currency, ApiError> {
    Currency::new(value).map_err(|_| ApiError::bad_request())
}

fn make_fx_record(
    currency: &str,
    input: &FxRequest,
    activity_date: NaiveDate,
) -> Result<TransactionFx, ApiError> {
    let rate = decimal(&input.rate)?;
    if rate <= Decimal::ZERO
        || input.source.trim().is_empty()
        || input.source.chars().count() > 100
        || input.observed_at > activity_date
    {
        return Err(ApiError::bad_request());
    }
    Ok(TransactionFx {
        source_currency: currency.to_owned(),
        rate,
        source: input.source.trim().to_owned(),
        observed_at: input.observed_at,
    })
}
