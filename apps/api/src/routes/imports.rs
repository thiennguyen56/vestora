use std::io::Cursor;

use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    routing::{get, patch, post},
};
use calamine::{Data, DataType, Reader, Xlsx, open_workbook_from_rs};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use sqlx::Row;
use uuid::Uuid;
use vestora_domain::{Currency, Trade, TradeSide, apply_trade};
use vestora_persistence::{ActivityStart, JournalDraft, TransactionFx, TransactionValues};

use crate::auth::{ApiError, ApiState, CurrentUser};

const MAX_WORKBOOK_BYTES: usize = 10 * 1024 * 1024;
// Excel's cached formula results use binary floats; source amounts may differ by a few millidong.
#[cfg(test)]
fn source_amount_tolerance() -> Decimal {
    Decimal::new(1, 2)
}

pub fn router() -> Router<ApiState> {
    Router::new()
        .route("/", get(list_imports).post(upload_workbook))
        .route("/{batch_id}", get(get_import))
        .route("/{batch_id}/mappings", patch(update_mapping))
        .route("/{batch_id}/fx", patch(update_fx))
        .route("/{batch_id}/fx/fetch", post(fetch_frankfurter_fx))
        .route("/{batch_id}/review", patch(update_review))
        .route("/{batch_id}/commit", post(commit_import))
        .layer(DefaultBodyLimit::max(MAX_WORKBOOK_BYTES))
}

#[derive(Serialize, FromRow)]
struct ImportSummary {
    id: Uuid,
    filename: String,
    status: String,
    sheet_count: i16,
    formula_count: i32,
    transaction_count: i32,
    unresolved_trade_rows: i64,
    missing_fee_rows: i64,
    missing_fx_rows: i64,
    carried_fx_rows: i64,
    missing_required_data_rows: i64,
    amount_mismatch_rows: i64,
}

async fn list_imports(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
) -> Result<Json<Vec<ImportSummary>>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let rows = sqlx::query_as::<_, ImportSummary>(
        "SELECT batch.id, batch.filename, batch.status, batch.sheet_count, batch.formula_count, \
                batch.transaction_count, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    (row.account_id IS NULL OR row.asset_id IS NULL)) \
                    AS unresolved_trade_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fees IS NULL) \
                    AS missing_fee_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fx_rate IS NULL) \
                    AS missing_fx_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fx_observed_at < row.activity_date) \
                    AS carried_fx_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    (row.activity_date IS NULL OR row.quantity IS NULL OR row.unit_price IS NULL OR row.amount IS NULL)) \
                    AS missing_required_data_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    ABS(row.amount - row.quantity * row.unit_price) > 0.01) \
                    AS amount_mismatch_rows \
         FROM import_batches batch LEFT JOIN import_rows row ON row.batch_id = batch.id \
         WHERE batch.portfolio_id = $1 \
         GROUP BY batch.id ORDER BY batch.created_at DESC",
    )
    .bind(portfolio_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    Ok(Json(rows))
}

async fn upload_workbook(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path(portfolio_id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<ImportSummary>), ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    if body.is_empty() || body.len() > MAX_WORKBOOK_BYTES {
        return Err(ApiError::bad_request());
    }
    let filename = headers
        .get("x-filename")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(['/', '\\']).next())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 255)
        .unwrap_or("workbook.xlsx")
        .to_owned();
    let parsed = parse_workbook(&body).map_err(|_| ApiError::bad_request())?;
    let digest = Sha256::digest(&body).to_vec();
    let mut tx = state.pool.begin().await.map_err(ApiError::from_database)?;
    let batch_id: Uuid = sqlx::query_scalar(
        "INSERT INTO import_batches \
            (portfolio_id, filename, source_sha256, sheet_count, formula_count, transaction_count) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (portfolio_id, source_sha256) DO UPDATE SET filename = EXCLUDED.filename \
         RETURNING id",
    )
    .bind(portfolio_id)
    .bind(filename)
    .bind(digest)
    .bind(parsed.sheet_count as i16)
    .bind(parsed.formula_count as i32)
    .bind(parsed.transaction_count as i32)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::from_database)?;

    let existing_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM import_rows WHERE batch_id = $1")
            .bind(batch_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from_database)?;
    if existing_rows == 0 {
        for row in parsed.rows {
            sqlx::query(
                "INSERT INTO import_rows \
                    (batch_id, sheet_name, source_row, row_kind, raw_values, formulas, cached_values, \
                     source_asset, activity_date, source_currency, quantity, unit_price, amount, warnings) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(batch_id)
            .bind(row.sheet_name)
            .bind(row.source_row)
            .bind(row.row_kind)
            .bind(json!(row.raw_values))
            .bind(json!(row.formulas))
            .bind(json!(row.cached_values))
            .bind(row.source_asset)
            .bind(row.activity_date)
            .bind(row.source_currency)
            .bind(row.quantity)
            .bind(row.unit_price)
            .bind(row.amount)
            .bind(json!(row.warnings))
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from_database)?;
        }
    }
    tx.commit().await.map_err(ApiError::from_database)?;
    let summary = load_summary(&state, portfolio_id, batch_id).await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

#[derive(Serialize)]
struct ImportDetail {
    summary: ImportSummary,
    decisions: Value,
    rows: Vec<ImportRow>,
    source_assets: Vec<String>,
    audit_events: Vec<ImportAuditEvent>,
}

#[derive(Serialize, FromRow)]
struct ImportAuditEvent {
    id: Uuid,
    actor_user_id: Uuid,
    action: String,
    payload: Value,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Serialize, FromRow)]
struct ImportRow {
    id: Uuid,
    sheet_name: String,
    source_row: i32,
    row_kind: String,
    raw_values: Value,
    formulas: Value,
    cached_values: Value,
    source_asset: Option<String>,
    activity_date: Option<NaiveDate>,
    source_currency: Option<String>,
    quantity: Option<String>,
    unit_price: Option<String>,
    amount: Option<String>,
    fees: Option<String>,
    account_id: Option<Uuid>,
    asset_id: Option<Uuid>,
    fx_rate: Option<String>,
    fx_rate_vnd_per_usd: Option<String>,
    fx_source: Option<String>,
    fx_observed_at: Option<NaiveDate>,
    decision: Option<String>,
    transaction_id: Option<Uuid>,
    warnings: Value,
}

async fn get_import(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ImportDetail>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    let summary = load_summary(&state, portfolio_id, batch_id).await?;
    let decisions: Value = sqlx::query_scalar(
        "SELECT review_decisions FROM import_batches WHERE id = $1 AND portfolio_id = $2",
    )
    .bind(batch_id)
    .bind(portfolio_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    let rows = sqlx::query_as::<_, ImportRow>(
        "SELECT id, sheet_name, source_row, row_kind, raw_values, formulas, cached_values, \
                source_asset, activity_date, source_currency::TEXT AS source_currency, \
                quantity::TEXT AS quantity, unit_price::TEXT AS unit_price, amount::TEXT AS amount, \
                fees::TEXT AS fees, account_id, asset_id, fx_rate::TEXT AS fx_rate, fx_source, \
                CASE WHEN fx_rate > 0 THEN ROUND(1::NUMERIC / fx_rate, 6)::TEXT END AS fx_rate_vnd_per_usd, \
                fx_observed_at, decision, transaction_id, warnings \
         FROM import_rows WHERE batch_id = $1 ORDER BY sheet_name, source_row",
    )
    .bind(batch_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    let source_assets = sqlx::query_scalar(
        "SELECT DISTINCT source_asset FROM import_rows \
         WHERE batch_id = $1 AND source_asset IS NOT NULL ORDER BY source_asset",
    )
    .bind(batch_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    let audit_events = sqlx::query_as::<_, ImportAuditEvent>(
        "SELECT id, actor_user_id, action, payload, created_at \
         FROM import_audit_events WHERE batch_id = $1 ORDER BY created_at, id",
    )
    .bind(batch_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    Ok(Json(ImportDetail {
        summary,
        decisions,
        rows,
        source_assets,
        audit_events,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MappingRequest {
    source_asset: String,
    account_id: Uuid,
    asset_id: Uuid,
}

async fn update_mapping(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<MappingRequest>,
) -> Result<Json<ImportSummary>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    ensure_open_batch(&state, portfolio_id, batch_id).await?;
    ensure_no_posted_rows(&state, batch_id).await?;
    if input.source_asset.trim().is_empty() {
        return Err(ApiError::bad_request());
    }
    let matches: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM accounts WHERE portfolio_id = $1 AND id = $2) \
          AND EXISTS (SELECT 1 FROM assets WHERE portfolio_id = $1 AND id = $3)",
    )
    .bind(portfolio_id)
    .bind(input.account_id)
    .bind(input.asset_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    if !matches {
        return Err(ApiError::not_found());
    }
    let changed = sqlx::query(
        "UPDATE import_rows SET account_id = $3, asset_id = $4 \
         WHERE batch_id = $1 AND row_kind = 'trade' AND source_asset = $2",
    )
    .bind(batch_id)
    .bind(input.source_asset.trim())
    .bind(input.account_id)
    .bind(input.asset_id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::from_database)?
    .rows_affected();
    if changed == 0 {
        return Err(ApiError::not_found());
    }
    record_import_event(
        &state,
        batch_id,
        user.id,
        "mapping_updated",
        json!({
            "source_asset": input.source_asset,
            "account_id": input.account_id,
            "asset_id": input.asset_id,
            "affected_rows": changed
        }),
    )
    .await?;
    Ok(Json(load_summary(&state, portfolio_id, batch_id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FxRequest {
    activity_date: NaiveDate,
    rate: String,
    source: String,
    observed_at: NaiveDate,
}

async fn update_fx(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<FxRequest>,
) -> Result<Json<ImportSummary>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    ensure_open_batch(&state, portfolio_id, batch_id).await?;
    ensure_no_posted_rows(&state, batch_id).await?;
    let rate = input
        .rate
        .parse::<Decimal>()
        .map_err(|_| ApiError::bad_request())?;
    if rate <= Decimal::ZERO
        || input.source.trim().is_empty()
        || input.observed_at > input.activity_date
    {
        return Err(ApiError::bad_request());
    }
    let changed = sqlx::query(
        "UPDATE import_rows SET fx_rate = $3, fx_source = $4, fx_observed_at = $5 \
         WHERE batch_id = $1 AND row_kind = 'trade' AND activity_date = $2 AND source_currency = 'VND'",
    )
    .bind(batch_id)
    .bind(input.activity_date)
    .bind(rate)
    .bind(input.source.trim())
    .bind(input.observed_at)
    .execute(&state.pool)
    .await
    .map_err(ApiError::from_database)?
    .rows_affected();
    if changed == 0 {
        return Err(ApiError::not_found());
    }
    record_import_event(
        &state,
        batch_id,
        user.id,
        "fx_updated",
        json!({
            "activity_date": input.activity_date,
            "rate": rate.to_string(),
            "source": input.source,
            "observed_at": input.observed_at,
            "affected_rows": changed
        }),
    )
    .await?;
    Ok(Json(load_summary(&state, portfolio_id, batch_id).await?))
}

#[derive(Deserialize)]
struct FrankfurterRate {
    date: NaiveDate,
    base: String,
    quote: String,
    rate: Value,
    providers: Option<Value>,
}

#[derive(Serialize)]
struct FxFetchResponse {
    updated_dates: usize,
    missing_dates: Vec<NaiveDate>,
    carried_dates: Vec<NaiveDate>,
}

async fn fetch_frankfurter_fx(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<FxFetchResponse>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    ensure_open_batch(&state, portfolio_id, batch_id).await?;
    ensure_no_posted_rows(&state, batch_id).await?;
    let dates = sqlx::query_scalar::<_, NaiveDate>(
        "SELECT DISTINCT activity_date FROM import_rows \
         WHERE batch_id = $1 AND row_kind = 'trade' AND activity_date IS NOT NULL ORDER BY activity_date",
    )
    .bind(batch_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    let (Some(first), Some(last)) = (dates.first(), dates.last()) else {
        return Err(ApiError::conflict());
    };
    let from = first.to_string();
    let to = last.to_string();
    let response = reqwest::Client::builder()
        // Frankfurter's expanded historical response includes provider details for audit.
        // It can take longer than the ordinary API calls, so give it a wider timeout.
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|_| ApiError::internal())?
        .get("https://api.frankfurter.dev/v2/rates")
        .query(&[
            ("base", "VND"),
            ("quotes", "USD"),
            ("from", from.as_str()),
            ("to", to.as_str()),
            ("expand", "providers"),
        ])
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(%error, "Frankfurter FX request failed");
            ApiError::internal()
        })?
        .error_for_status()
        .map_err(|error| {
            tracing::warn!(%error, "Frankfurter FX provider returned an error status");
            ApiError::internal()
        })?
        .json::<Vec<FrankfurterRate>>()
        .await
        .map_err(|error| {
            tracing::warn!(%error, "Frankfurter FX response could not be decoded");
            ApiError::internal()
        })?;

    let mut updated_dates = 0;
    let mut missing_dates = Vec::new();
    let mut carried_dates = Vec::new();
    for activity_date in dates {
        let Some(rate_row) = response
            .iter()
            .filter(|row| row.base == "VND" && row.quote == "USD" && row.date <= activity_date)
            .max_by_key(|row| row.date)
        else {
            missing_dates.push(activity_date);
            continue;
        };
        let rate = rate_row
            .rate
            .as_number()
            .map(ToString::to_string)
            .or_else(|| rate_row.rate.as_str().map(ToOwned::to_owned))
            .and_then(|value| value.parse::<Decimal>().ok())
            .filter(|rate| *rate > Decimal::ZERO)
            .ok_or_else(ApiError::internal)?;
        let source = format!(
            "Frankfurter v2 blended; providers={}",
            rate_row
                .providers
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_else(|| "not returned".to_owned())
        );
        sqlx::query(
            "UPDATE import_rows SET fx_rate = $3, fx_source = $4, fx_observed_at = $5 \
             WHERE batch_id = $1 AND row_kind = 'trade' AND activity_date = $2 AND source_currency = 'VND'",
        )
        .bind(batch_id)
        .bind(activity_date)
        .bind(rate)
        .bind(source.clone())
        .bind(rate_row.date)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_database)?;
        record_import_event(
            &state,
            batch_id,
            user.id,
            "fx_updated",
            json!({
                "activity_date": activity_date,
                "rate": rate.to_string(),
                "source": source,
                "observed_at": rate_row.date,
                "provider_details": rate_row.providers.as_ref()
            }),
        )
        .await?;
        updated_dates += 1;
        if rate_row.date < activity_date {
            carried_dates.push(activity_date);
        }
    }
    Ok(Json(FxFetchResponse {
        updated_dates,
        missing_dates,
        carried_dates,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewRequest {
    confirm_missing_fees_are_zero: bool,
    exclude_cash_layer_from_ledger: bool,
    exclude_undated_snapshot_from_ledger: bool,
    preserve_allocation_policy_for_later: bool,
    accept_carried_forward_fx: bool,
}

async fn update_review(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReviewRequest>,
) -> Result<Json<ImportSummary>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    ensure_open_batch(&state, portfolio_id, batch_id).await?;
    ensure_no_posted_rows(&state, batch_id).await?;
    if input.confirm_missing_fees_are_zero {
        sqlx::query(
            "UPDATE import_rows SET fees = 0, warnings = warnings - 'Fee data is absent from the source row and requires review.' \
             WHERE batch_id = $1 AND row_kind = 'trade' AND fees IS NULL",
        )
        .bind(batch_id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_database)?;
    }
    let decisions = json!({
        "missing_fees_confirmed_zero": input.confirm_missing_fees_are_zero,
        "cash_layer_excluded_from_ledger": input.exclude_cash_layer_from_ledger,
        "undated_snapshot_excluded_from_ledger": input.exclude_undated_snapshot_from_ledger,
        "allocation_policy_preserved_for_later": input.preserve_allocation_policy_for_later,
        "carried_forward_fx_accepted": input.accept_carried_forward_fx
    });
    sqlx::query("UPDATE import_batches SET review_decisions = $2 WHERE id = $1")
        .bind(batch_id)
        .bind(sqlx::types::Json(decisions.clone()))
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_database)?;
    record_import_event(&state, batch_id, user.id, "review_updated", decisions).await?;
    Ok(Json(load_summary(&state, portfolio_id, batch_id).await?))
}

async fn ensure_open_batch(
    state: &ApiState,
    portfolio_id: Uuid,
    batch_id: Uuid,
) -> Result<(), ApiError> {
    let status: String =
        sqlx::query_scalar("SELECT status FROM import_batches WHERE id = $1 AND portfolio_id = $2")
            .bind(batch_id)
            .bind(portfolio_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::from_database)?
            .ok_or_else(ApiError::not_found)?;
    if status != "staged" {
        return Err(ApiError::conflict());
    }
    Ok(())
}

async fn ensure_no_posted_rows(state: &ApiState, batch_id: Uuid) -> Result<(), ApiError> {
    let has_posted_rows: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM import_rows WHERE batch_id = $1 AND transaction_id IS NOT NULL)",
    )
    .bind(batch_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    if has_posted_rows {
        return Err(ApiError::conflict());
    }
    Ok(())
}

#[derive(Serialize)]
struct CommitResponse {
    batch_id: Uuid,
    posted_transactions: usize,
    status: &'static str,
}

async fn commit_import(
    State(state): State<ApiState>,
    Extension(user): Extension<CurrentUser>,
    Path((portfolio_id, batch_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<CommitResponse>, ApiError> {
    owned_portfolio(&state, user.id, portfolio_id).await?;
    ensure_open_batch(&state, portfolio_id, batch_id).await?;
    let summary = load_summary(&state, portfolio_id, batch_id).await?;
    let decisions: Value = sqlx::query_scalar(
        "SELECT review_decisions FROM import_batches WHERE id = $1 AND portfolio_id = $2",
    )
    .bind(batch_id)
    .bind(portfolio_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    let reviewed = decisions["missing_fees_confirmed_zero"] == true
        && decisions["cash_layer_excluded_from_ledger"] == true
        && decisions["undated_snapshot_excluded_from_ledger"] == true
        && decisions["allocation_policy_preserved_for_later"] == true
        && (summary.carried_fx_rows == 0 || decisions["carried_forward_fx_accepted"] == true);
    if !reviewed
        || summary.unresolved_trade_rows > 0
        || summary.missing_fee_rows > 0
        || summary.missing_fx_rows > 0
        || summary.missing_required_data_rows > 0
        || summary.amount_mismatch_rows > 0
    {
        return Err(ApiError::conflict());
    }

    let portfolio_currency =
        vestora_persistence::portfolio_reporting_currency(&state.pool, portfolio_id)
            .await
            .map_err(ApiError::from_database)?
            .ok_or_else(ApiError::not_found)?;
    if portfolio_currency != "USD" {
        return Err(ApiError::bad_request());
    }
    let reporting_currency =
        Currency::new(portfolio_currency).map_err(|_| ApiError::bad_request())?;
    let rows = sqlx::query(
        "SELECT id, source_asset, activity_date, source_currency::TEXT AS source_currency, \
                quantity, unit_price, fees, account_id, asset_id, fx_rate, fx_source, fx_observed_at, \
                transaction_id \
         FROM import_rows WHERE batch_id = $1 AND row_kind = 'trade' \
         ORDER BY activity_date, source_row",
    )
    .bind(batch_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_database)?;

    for row in rows {
        let row_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal())?;
        if row
            .try_get::<Option<Uuid>, _>("transaction_id")
            .map_err(|_| ApiError::internal())?
            .is_some()
        {
            continue;
        }
        let account_id: Uuid = row
            .try_get::<Option<Uuid>, _>("account_id")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let asset_id: Uuid = row
            .try_get::<Option<Uuid>, _>("asset_id")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let activity_date: NaiveDate = row
            .try_get::<Option<NaiveDate>, _>("activity_date")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let quantity: Decimal = row
            .try_get::<Option<Decimal>, _>("quantity")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let unit_price: Decimal = row
            .try_get::<Option<Decimal>, _>("unit_price")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let fees: Decimal = row
            .try_get::<Option<Decimal>, _>("fees")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let rate: Decimal = row
            .try_get::<Option<Decimal>, _>("fx_rate")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let source: String = row
            .try_get::<Option<String>, _>("fx_source")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let observed_at: NaiveDate = row
            .try_get::<Option<NaiveDate>, _>("fx_observed_at")
            .map_err(|_| ApiError::internal())?
            .ok_or_else(ApiError::conflict)?;
        let source_currency: String = row
            .try_get("source_currency")
            .map_err(|_| ApiError::internal())?;
        if source_currency != "VND" || observed_at > activity_date || rate <= Decimal::ZERO {
            return Err(ApiError::conflict());
        }
        let trade_currency =
            Currency::new(source_currency.clone()).map_err(|_| ApiError::bad_request())?;
        let idempotency_hash = Sha256::digest(row_id.as_bytes());
        let mut activity = match vestora_persistence::begin_activity(
            &state.pool,
            portfolio_id,
            &[account_id],
            &format!("workbook:{batch_id}:{row_id}"),
            &idempotency_hash,
        )
        .await
        .map_err(ApiError::from_finance)?
        {
            ActivityStart::Replay(existing) => {
                sqlx::query("UPDATE import_rows SET transaction_id = $2 WHERE id = $1")
                    .bind(row_id)
                    .bind(existing.id)
                    .execute(&state.pool)
                    .await
                    .map_err(ApiError::from_database)?;
                continue;
            }
            ActivityStart::Locked(activity) => activity,
        };
        if activity
            .latest_asset_activity_date(account_id, asset_id)
            .await
            .map_err(|_| ApiError::internal())?
            .is_some_and(|latest| activity_date < latest)
        {
            return Err(ApiError::conflict());
        }
        let posting = apply_trade(
            account_id,
            asset_id,
            &activity
                .position(account_id, asset_id)
                .await
                .map_err(|_| ApiError::internal())?,
            &Trade {
                side: TradeSide::Buy,
                quantity,
                unit_price,
                fees,
                currency: trade_currency,
                fx_rate_to_reporting: rate,
            },
            &reporting_currency,
        )
        .map_err(|_| ApiError::conflict())?;
        let idempotency_key = format!("workbook:{batch_id}:{row_id}");
        let request_hash = Sha256::digest(row_id.as_bytes()).to_vec();
        let request_data =
            json!({"import_batch": batch_id, "import_row": row_id, "source": "xlsx"});
        let posted = activity
            .post_journal(JournalDraft {
                portfolio_id,
                account_id,
                asset_id: Some(asset_id),
                transaction_type: "buy".to_owned(),
                activity_date,
                idempotency_key,
                request_hash,
                request_data,
                reverses_transaction_id: None,
                reporting_currency: reporting_currency.code().to_owned(),
                values: TransactionValues {
                    quantity: Some(quantity),
                    unit_price: Some(unit_price),
                    fees: Some(fees),
                    amount: Some(
                        quantity
                            .checked_mul(unit_price)
                            .ok_or_else(ApiError::conflict)?,
                    ),
                    currency: Some(source_currency),
                    ..TransactionValues::default()
                },
                fx: vec![TransactionFx {
                    source_currency: "VND".to_owned(),
                    rate,
                    source,
                    observed_at,
                }],
                lines: posting.lines,
            })
            .await
            .map_err(ApiError::from_finance)?;
        sqlx::query("UPDATE import_rows SET transaction_id = $2 WHERE id = $1")
            .bind(row_id)
            .bind(posted.id)
            .execute(&state.pool)
            .await
            .map_err(ApiError::from_database)?;
    }

    sqlx::query(
        "UPDATE import_batches SET status = 'committed' WHERE id = $1 AND portfolio_id = $2",
    )
    .bind(batch_id)
    .bind(portfolio_id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    record_import_event(
        &state,
        batch_id,
        user.id,
        "committed",
        json!({ "transaction_count": summary.transaction_count }),
    )
    .await?;
    Ok(Json(CommitResponse {
        batch_id,
        posted_transactions: summary.transaction_count as usize,
        status: "committed",
    }))
}

struct ParsedRow {
    sheet_name: String,
    source_row: i32,
    row_kind: &'static str,
    raw_values: Map<String, Value>,
    formulas: Map<String, Value>,
    cached_values: Map<String, Value>,
    source_asset: Option<String>,
    activity_date: Option<chrono::NaiveDate>,
    source_currency: Option<String>,
    quantity: Option<rust_decimal::Decimal>,
    unit_price: Option<rust_decimal::Decimal>,
    amount: Option<rust_decimal::Decimal>,
    warnings: Vec<String>,
}

struct ParsedTrade {
    asset: String,
    date: Option<chrono::NaiveDate>,
    quantity: Option<rust_decimal::Decimal>,
    price: Option<rust_decimal::Decimal>,
    amount: Option<rust_decimal::Decimal>,
}

struct ParsedWorkbook {
    sheet_count: usize,
    formula_count: usize,
    transaction_count: usize,
    rows: Vec<ParsedRow>,
}

fn parse_workbook(bytes: &[u8]) -> Result<ParsedWorkbook, calamine::Error> {
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes))?;
    let names = workbook.sheet_names().to_vec();
    if names.len() != 5 {
        return Err(calamine::Error::Msg("expected five workbook sheets"));
    }

    let mut rows = Vec::new();
    let mut formula_count = 0;
    let mut transaction_count = 0;
    for sheet_name in &names {
        let range = workbook.worksheet_range(sheet_name)?;
        let formulas = workbook.worksheet_formula(sheet_name)?;
        for formula_row in formulas.rows() {
            formula_count += formula_row
                .iter()
                .filter(|formula| !formula.is_empty())
                .count();
        }
        let (start_row, start_column) = range.start().unwrap_or((0, 0));
        for (row_offset, cells) in range.rows().enumerate() {
            let source_row = start_row + row_offset as u32 + 1;
            let mut raw_values = Map::new();
            let mut cached_values = Map::new();
            let mut formula_values = Map::new();
            for (column_offset, cell) in cells.iter().enumerate() {
                let reference = cell_reference(source_row, start_column + column_offset as u32 + 1);
                let value = data_value(cell);
                if !cell.is_empty() {
                    raw_values.insert(reference.clone(), value.clone());
                    cached_values.insert(reference.clone(), value);
                }
                if let Some(formula) =
                    formulas.get_value((source_row - 1, start_column + column_offset as u32))
                    && !formula.is_empty()
                {
                    formula_values.insert(reference, Value::String(formula.clone()));
                }
            }
            if raw_values.is_empty() {
                continue;
            }
            let trade = if sheet_name.starts_with("Investment Portfolio") && source_row >= 24 {
                normalize_trade(source_row, &cached_values)
            } else {
                None
            };
            if let Some(ParsedTrade {
                asset,
                date,
                quantity,
                price,
                amount,
            }) = trade
            {
                transaction_count += 1;
                rows.push(ParsedRow {
                    sheet_name: sheet_name.clone(),
                    source_row: source_row as i32,
                    row_kind: "trade",
                    raw_values,
                    formulas: formula_values,
                    cached_values,
                    source_asset: Some(asset),
                    activity_date: date,
                    source_currency: Some("VND".to_owned()),
                    quantity,
                    unit_price: price,
                    amount,
                    warnings: vec![
                        "Account mapping is required; the workbook does not identify a custody account.".to_owned(),
                        "Fee data is absent from the source row and requires review.".to_owned(),
                        "A sourced VND-to-USD reporting rate is required before posting.".to_owned(),
                    ],
                });
            } else {
                rows.push(ParsedRow {
                    sheet_name: sheet_name.clone(),
                    source_row: source_row as i32,
                    row_kind: "workbook_data",
                    raw_values,
                    formulas: formula_values,
                    cached_values,
                    source_asset: None,
                    activity_date: None,
                    source_currency: None,
                    quantity: None,
                    unit_price: None,
                    amount: None,
                    warnings: Vec::new(),
                });
            }
        }
    }
    Ok(ParsedWorkbook {
        sheet_count: names.len(),
        formula_count,
        transaction_count,
        rows,
    })
}

fn normalize_trade(row: u32, values: &Map<String, Value>) -> Option<ParsedTrade> {
    let asset = values.get(&format!("B{row}"))?.as_str()?.trim().to_owned();
    let side = values.get(&format!("C{row}"))?.as_str()?;
    if side != "Buy" {
        return None;
    }
    let date = values
        .get(&format!("A{row}"))?
        .as_str()
        .and_then(parse_excel_date);
    let quantity = decimal_cell(values, &format!("D{row}"));
    let price = decimal_cell(values, &format!("E{row}"));
    let amount = decimal_cell(values, &format!("F{row}"));
    Some(ParsedTrade {
        asset,
        date,
        quantity,
        price,
        amount,
    })
}

fn decimal_cell(values: &Map<String, Value>, key: &str) -> Option<rust_decimal::Decimal> {
    values.get(key)?.as_str()?.parse().ok()
}

fn parse_excel_date(value: &str) -> Option<chrono::NaiveDate> {
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Some(date);
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Some(date);
    }
    let serial: i64 = value.parse::<f64>().ok()?.floor() as i64;
    chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?
        .checked_add_signed(chrono::Duration::days(serial))
}

fn data_value(value: &Data) -> Value {
    match value {
        Data::Empty => Value::Null,
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => {
            Value::String(text.clone())
        }
        Data::Int(number) => Value::String(number.to_string()),
        Data::Float(number) => Value::String(number.to_string()),
        Data::Bool(value) => Value::Bool(*value),
        Data::DateTime(value) => value
            .as_datetime()
            .map(|date| Value::String(date.to_string()))
            .unwrap_or(Value::String(value.as_f64().to_string())),
        Data::Error(error) => Value::String(error.to_string()),
    }
}

fn cell_reference(row: u32, mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push((b'A' + (column % 26) as u8) as char);
        column /= 26;
    }
    letters.iter().rev().collect::<String>() + &row.to_string()
}

async fn load_summary(
    state: &ApiState,
    portfolio_id: Uuid,
    batch_id: Uuid,
) -> Result<ImportSummary, ApiError> {
    sqlx::query_as::<_, ImportSummary>(
        "SELECT batch.id, batch.filename, batch.status, batch.sheet_count, batch.formula_count, \
                batch.transaction_count, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    (row.account_id IS NULL OR row.asset_id IS NULL)) \
                    AS unresolved_trade_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fees IS NULL) \
                    AS missing_fee_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fx_rate IS NULL) \
                    AS missing_fx_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND row.fx_observed_at < row.activity_date) \
                    AS carried_fx_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    (row.activity_date IS NULL OR row.quantity IS NULL OR row.unit_price IS NULL OR row.amount IS NULL)) \
                    AS missing_required_data_rows, \
                COUNT(row.id) FILTER (WHERE row.row_kind = 'trade' AND \
                    ABS(row.amount - row.quantity * row.unit_price) > 0.01) \
                    AS amount_mismatch_rows \
         FROM import_batches batch LEFT JOIN import_rows row ON row.batch_id = batch.id \
         WHERE batch.portfolio_id = $1 AND batch.id = $2 GROUP BY batch.id",
    )
    .bind(portfolio_id)
    .bind(batch_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_database)
}

async fn record_import_event(
    state: &ApiState,
    batch_id: Uuid,
    actor_user_id: Uuid,
    action: &str,
    payload: Value,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO import_audit_events (batch_id, actor_user_id, action, payload) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(batch_id)
    .bind(actor_user_id)
    .bind(action)
    .bind(sqlx::types::Json(payload))
    .execute(&state.pool)
    .await
    .map_err(ApiError::from_database)?;
    Ok(())
}

async fn owned_portfolio(
    state: &ApiState,
    user_id: Uuid,
    portfolio_id: Uuid,
) -> Result<(), ApiError> {
    vestora_persistence::find_portfolio(&state.pool, user_id, portfolio_id)
        .await
        .map_err(ApiError::from_database)?
        .ok_or_else(ApiError::not_found)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{cell_reference, parse_workbook, source_amount_tolerance};
    use std::{env, fs};

    #[test]
    fn builds_excel_cell_references() {
        assert_eq!(cell_reference(24, 1), "A24");
        assert_eq!(cell_reference(1, 27), "AA1");
    }

    #[test]
    #[ignore = "requires the local workbook; run with VESTORA_WORKBOOK_PATH set"]
    fn inspects_the_supplied_workbook() {
        let path = env::var("VESTORA_WORKBOOK_PATH").expect("workbook path is set");
        let bytes = fs::read(path).expect("workbook can be read");
        let parsed = parse_workbook(&bytes).expect("workbook can be parsed");
        assert_eq!(parsed.sheet_count, 5);
        assert_eq!(parsed.formula_count, 259);
        assert_eq!(parsed.transaction_count, 109);
        let missing_trade_fields = parsed
            .rows
            .iter()
            .filter(|row| row.row_kind == "trade")
            .filter(|row| {
                row.activity_date.is_none()
                    || row.quantity.is_none()
                    || row.unit_price.is_none()
                    || row.amount.is_none()
            })
            .count();
        let amount_mismatches = parsed
            .rows
            .iter()
            .filter(|row| row.row_kind == "trade")
            .filter(|row| {
                matches!((row.quantity, row.unit_price, row.amount), (Some(q), Some(p), Some(a)) if q.checked_mul(p).is_none_or(|calculated| (calculated - a).abs() > source_amount_tolerance()))
            })
            .count();
        let largest_amount_difference = parsed
            .rows
            .iter()
            .filter(|row| row.row_kind == "trade")
            .filter_map(|row| {
                row.quantity?
                    .checked_mul(row.unit_price?)?
                    .checked_sub(row.amount?)
                    .map(|difference| difference.abs())
            })
            .max()
            .unwrap_or_default();
        assert!(largest_amount_difference <= source_amount_tolerance());
        println!(
            "sheets={}, formulas={}, transactions={}, missing_trade_fields={}, amount_mismatches={}, largest_amount_difference={}",
            parsed.sheet_count,
            parsed.formula_count,
            parsed.transaction_count,
            missing_trade_fields,
            amount_mismatches,
            largest_amount_difference
        );
    }
}
