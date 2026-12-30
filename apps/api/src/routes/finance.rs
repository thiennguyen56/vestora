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
        .route(
            "/transactions",
            get(list_transactions).post(create_transaction),
        )
        .route("/positions", get(list_positions))
        .route("/holdings", get(holdings))
        .route("/instruments", get(instruments))
        .route("/daily-closes", get(daily_closes))
        .route("/market-quotes", get(market_quotes).post(refresh_quotes))
        .route(
            "/assets/{asset_id}/prices",
            axum::routing::post(record_price),
        )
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
    let account = vestora_persistence::create_account_with_limit(
        &state.pool,
        portfolio_id,
        name,
        &input.account_type,
        currency.code(),
        vestora_persistence::MAX_ACCOUNTS_PER_PORTFOLIO,
    )
    .await
    .map_err(ApiError::from_database)?;
    let account = account.ok_or_else(ApiError::account_limit_reached)?;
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
    instrument_id: String,
}

async fn create_asset(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
    Json(input): Json<CreateAssetRequest>,
) -> Result<(StatusCode, Json<vestora_persistence::Asset>), ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let asset = sqlx::query_as::<_,vestora_persistence::Asset>(
        "INSERT INTO assets (portfolio_id,symbol,name,asset_type,quote_currency,market_pair,instrument_id)
         SELECT $1,symbol,coalesce(display_name,symbol || ' · ' || venue),asset_type,valuation_currency,market_pair,instrument_id
         FROM onboarding_instruments WHERE instrument_id=$2 AND listed
         ON CONFLICT(portfolio_id,instrument_id) DO UPDATE SET instrument_id=excluded.instrument_id
         RETURNING id,symbol,name,asset_type,quote_currency::text")
         .bind(portfolio_id).bind(input.instrument_id).fetch_optional(&state.pool).await
         .map_err(ApiError::from_database)?.ok_or_else(ApiError::bad_request)?;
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

    let mut journal_currency = portfolio.reporting_currency.clone();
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
                journal_currency = source.reporting_currency;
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
            reporting_currency: journal_currency,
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

async fn list_transactions(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let rows = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'id', t.id, 'date', t.activity_date, 'kind', t.transaction_type,
            'account', a.name, 'symbol', asset.symbol, 'quantity', v.quantity::text,
            'amount', v.amount::text, 'currency', v.currency, 'reversed', rev.id IS NOT NULL,
            'cost_vnd', CASE WHEN v.currency = 'VND' THEN (v.amount + coalesce(v.fees,0))::text END,
            'cost_usd', CASE WHEN e.reporting_currency = 'USD' THEN investment.reporting_amount::text END
         )
         FROM financial_transactions t
         JOIN accounts a ON a.id = t.account_id
         JOIN ledger_entries e ON e.transaction_id = t.id
         LEFT JOIN assets asset ON asset.id = t.asset_id
         LEFT JOIN transaction_values v ON v.transaction_id = t.id
         LEFT JOIN financial_transactions rev ON rev.reverses_transaction_id = t.id
         LEFT JOIN ledger_lines investment ON investment.ledger_entry_id = e.id
            AND investment.account_type = 'investment' AND t.transaction_type IN ('buy','opening_balance')
         WHERE t.portfolio_id = $1
         ORDER BY t.activity_date DESC, t.created_at DESC, t.id DESC",
    )
    .bind(portfolio_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    Ok(Json(rows))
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
            cost_basis: position.cost_basis.map(|value| value.to_string()),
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
    cost_basis: Option<String>,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManualPrice {
    observed_on: NaiveDate,
    price: String,
    quote_currency: String,
    vnd_per_usd: Option<String>,
    source: String,
}

async fn record_price(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, asset_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ManualPrice>,
) -> Result<StatusCode, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let price = decimal(&input.price)?;
    let fx = input.vnd_per_usd.as_deref().map(decimal).transpose()?;
    let valid_fx = match input.quote_currency.as_str() {
        "USD" => fx.is_none(),
        "VND" => fx.is_some_and(|rate| rate > Decimal::ZERO),
        _ => false,
    };
    if price <= Decimal::ZERO || !valid_fx {
        return Err(ApiError::bad_request());
    }
    let result = sqlx::query(
        "INSERT INTO manual_prices (asset_id, observed_on, price, quote_currency, vnd_per_usd, source, actor_id)
         SELECT id, $3, $4, quote_currency, $5, $6, $7 FROM assets
         WHERE portfolio_id = $1 AND id = $2 AND quote_currency = $8 AND $3::date <= CURRENT_DATE
           AND $3::date >= COALESCE((SELECT max(activity_date) FROM financial_transactions
              WHERE portfolio_id = $1 AND asset_id = $2), $3::date)",
    )
    .bind(portfolio_id).bind(asset_id).bind(input.observed_on).bind(price).bind(fx)
    .bind(valid_name(&input.source, 200)?).bind(user.id).bind(input.quote_currency)
    .execute(&state.pool).await.map_err(ApiError::from_database)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::bad_request());
    }
    Ok(StatusCode::CREATED)
}

async fn holdings(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let rows = vestora_persistence::list_positions(&state.pool, portfolio_id)
        .await
        .map_err(ApiError::from_database)?;
    let total = |field: fn(&vestora_persistence::PositionBalance) -> Option<Decimal>| {
        rows.iter()
            .try_fold(Decimal::ZERO, |sum, row| sum.checked_add(field(row)?))
    };
    let vnd = total(|p| p.cost_basis_vnd);
    // The supplied workbook has a summary-only fund. Never infer a purchase date.
    let pending: Option<(String, String)> = sqlx::query_as(
        "SELECT r.cached_values->>'F17', r.cached_values->>'B17'
         FROM import_batches b JOIN import_rows r ON r.batch_id = b.id
         WHERE b.portfolio_id = $1 AND b.status = 'committed'
           AND r.sheet_name LIKE 'Investment Portfolio%' AND r.source_row = 17
           AND r.cached_values->>'A17' = 'TCBF' AND r.cached_values ? 'B17' AND r.cached_values ? 'F17'
           AND NOT EXISTS (SELECT FROM financial_transactions t JOIN assets a ON a.id=t.asset_id
                           WHERE t.portfolio_id=$1 AND upper(a.symbol)='TCBF')
         ORDER BY b.created_at DESC LIMIT 1"
    ).bind(portfolio_id).fetch_optional(&state.pool).await.map_err(ApiError::from_database)?;
    let workbook = pending.map(|(units, amount)| {
        serde_json::json!({
            "quantity": units, "cost_vnd": amount,
            "combined_vnd": vnd.and_then(|sum| sum.checked_add(amount.parse().ok()?))
        })
    });
    Ok(Json(serde_json::json!({
        "positions": rows,
        "total_vnd": vnd,
        "total_usd": total(|p| p.cost_basis),
        "market_vnd": total(|p| p.market_vnd),
        "market_usd": total(|p| p.market_usd),
        "pending_tcbf": workbook
    })))
}

async fn refresh_quotes(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    owned_portfolio(&state, user.id, id).await?;
    crate::market::refresh(&state.pool, true)
        .await
        .map_err(ApiError::from_database)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn instruments(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    owned_portfolio(&state, user.id, id).await?;
    sqlx::query_scalar(
        "SELECT to_jsonb(i) FROM onboarding_instruments i WHERE listed ORDER BY symbol,venue",
    )
    .fetch_all(&state.pool)
    .await
    .map(Json)
    .map_err(ApiError::from_database)
}

async fn market_quotes(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    owned_portfolio(&state, user.id, id).await?;
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
        'pair',f.pair,'provider',q.provider,'observed_at',q.observed_at,
        'price',q.price::text,'stale',q.stale,'status',f.status,'attempted_at',f.attempted_at)
        FROM market_fetches f LEFT JOIN latest_quotes q USING (pair)
        WHERE f.pair IN ('USD/VND','USDT/VND') OR EXISTS(SELECT FROM assets a WHERE a.portfolio_id=$1 AND a.market_pair=f.pair) ORDER BY f.pair",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map(Json)
    .map_err(ApiError::from_database)
}

async fn daily_closes(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    owned_portfolio(&state, user.id, id).await?;
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
        'date',(observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date,
        'symbol',replace(split_part(pair,'/',1),'VN:',''),'price',price::text,'observed_at',observed_at)
        FROM market_quotes q WHERE provider='FireAnt' AND EXISTS(SELECT FROM assets a WHERE a.portfolio_id=$1 AND a.market_pair=q.pair)
        ORDER BY observed_at DESC, pair LIMIT 60",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map(Json)
    .map_err(ApiError::from_database)
}

#[cfg(test)]
mod directory_tests {
    use super::*;

    #[tokio::test]
    async fn onboarding_requires_an_owned_portfolio_and_listed_instrument() {
        let Ok(url) = std::env::var("VESTORA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = vestora_persistence::connect(&url).await.unwrap();
        vestora_persistence::migrate(&pool).await.unwrap();
        let id = vestora_persistence::resolve_user_id(
            &pool,
            "directory-test",
            &Uuid::new_v4().to_string(),
        )
        .await
        .unwrap();
        let portfolio = vestora_persistence::create_portfolio(&pool, id, "Directory test", "USD")
            .await
            .unwrap();
        let state = ApiState {
            pool,
            authenticator: None,
        };
        let create = |owner, instrument: &str| {
            create_asset(
                State(state.clone()),
                Extension(CurrentUser { id: owner }),
                Path(portfolio.id),
                Json(CreateAssetRequest {
                    instrument_id: instrument.to_owned(),
                }),
            )
        };
        assert!(create(id, "unlisted").await.is_err());
        assert!(create(Uuid::new_v4(), "OKX:XSPY").await.is_err());
        let first = create(id, "OKX:XSPY").await.unwrap().1.0;
        let second = create(id, "OKX:XSPY").await.unwrap().1.0;
        assert_eq!(first.id, second.id);
        assert_eq!(first.symbol, "XSPY");
    }
}
