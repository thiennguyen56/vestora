use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgPool, Row, types::Json};
use uuid::Uuid;
use vestora_domain::{LedgerLine, Position};

#[derive(Debug)]
pub enum FinanceError {
    MissingReportingBasis,
    Database(sqlx::Error),
    InvalidJournal,
    InvalidReference,
    IdempotencyConflict,
    ActivityOutOfOrder,
    ReversalUnavailable,
}

impl From<sqlx::Error> for FinanceError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Account {
    pub id: Uuid,
    pub name: String,
    pub account_type: String,
    pub default_currency: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Asset {
    pub id: Uuid,
    pub symbol: String,
    pub name: String,
    pub asset_type: String,
    pub quote_currency: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PositionBalance {
    pub account_id: Uuid,
    pub account_name: String,
    pub asset_id: Uuid,
    pub symbol: String,
    pub quantity: Decimal,
    pub cost_basis: Option<Decimal>,
    pub cost_basis_vnd: Option<Decimal>,
    pub observed_on: Option<NaiveDate>,
    pub price_source: Option<String>,
    pub price: Option<Decimal>,
    pub vnd_per_usd: Option<Decimal>,
    pub market_vnd: Option<Decimal>,
    pub market_usd: Option<Decimal>,
}

#[derive(Debug, Clone, FromRow)]
pub struct CashBalance {
    pub account_id: Uuid,
    pub account_name: String,
    pub currency: String,
    pub amount: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransactionSummary {
    pub id: Uuid,
    pub transaction_type: String,
    pub activity_date: NaiveDate,
}

#[derive(Debug, Clone)]
pub struct JournalDraft {
    pub portfolio_id: Uuid,
    pub account_id: Uuid,
    pub asset_id: Option<Uuid>,
    pub transaction_type: String,
    pub activity_date: NaiveDate,
    pub idempotency_key: String,
    pub request_hash: Vec<u8>,
    pub request_data: Value,
    pub reverses_transaction_id: Option<Uuid>,
    pub reporting_currency: String,
    pub values: TransactionValues,
    pub fx: Vec<TransactionFx>,
    pub lines: Vec<LedgerLine>,
}

#[derive(Debug, Clone, Default)]
pub struct TransactionValues {
    pub quantity: Option<Decimal>,
    pub unit_price: Option<Decimal>,
    pub fees: Option<Decimal>,
    pub amount: Option<Decimal>,
    pub destination_amount: Option<Decimal>,
    pub split_factor: Option<Decimal>,
    pub currency: Option<String>,
    pub destination_currency: Option<String>,
}

impl TransactionValues {
    fn is_empty(&self) -> bool {
        self.quantity.is_none()
            && self.unit_price.is_none()
            && self.fees.is_none()
            && self.amount.is_none()
            && self.destination_amount.is_none()
            && self.split_factor.is_none()
            && self.currency.is_none()
            && self.destination_currency.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct TransactionFx {
    pub source_currency: String,
    pub rate: Decimal,
    pub source: String,
    pub observed_at: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedTransaction {
    pub id: Uuid,
    pub replayed: bool,
}

pub enum ActivityStart<'a> {
    Replay(PostedTransaction),
    Locked(ActivityTransaction<'a>),
}

pub struct ActivityTransaction<'a> {
    transaction: sqlx::Transaction<'a, sqlx::Postgres>,
    portfolio_id: Uuid,
    idempotency_key: String,
    request_hash: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ReversalSource {
    pub id: Uuid,
    pub account_id: Uuid,
    pub asset_id: Option<Uuid>,
    pub activity_date: NaiveDate,
    pub reporting_currency: String,
    pub lines: Vec<LedgerLine>,
}

pub async fn begin_activity<'a>(
    pool: &'a PgPool,
    portfolio_id: Uuid,
    account_ids: &[Uuid],
    idempotency_key: &str,
    request_hash: &[u8],
) -> Result<ActivityStart<'a>, FinanceError> {
    if account_ids.is_empty() || idempotency_key.trim().is_empty() || request_hash.len() != 32 {
        return Err(FinanceError::InvalidJournal);
    }

    let mut transaction = pool.begin().await?;
    if let Some(existing) = idempotent_result(
        &mut transaction,
        portfolio_id,
        idempotency_key,
        request_hash,
    )
    .await?
    {
        transaction.rollback().await?;
        return Ok(ActivityStart::Replay(existing));
    }

    let mut account_ids = account_ids.to_vec();
    account_ids.sort_unstable();
    account_ids.dedup();
    let locked_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounts WHERE portfolio_id = $1 AND id = ANY($2) \
         ORDER BY id FOR UPDATE",
    )
    .bind(portfolio_id)
    .bind(&account_ids)
    .fetch_all(&mut *transaction)
    .await?;
    if locked_ids.len() != account_ids.len() {
        return Err(FinanceError::InvalidReference);
    }

    if let Some(existing) = idempotent_result(
        &mut transaction,
        portfolio_id,
        idempotency_key,
        request_hash,
    )
    .await?
    {
        transaction.rollback().await?;
        return Ok(ActivityStart::Replay(existing));
    }

    Ok(ActivityStart::Locked(ActivityTransaction {
        transaction,
        portfolio_id,
        idempotency_key: idempotency_key.to_owned(),
        request_hash: request_hash.to_vec(),
    }))
}

async fn idempotent_result(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    portfolio_id: Uuid,
    idempotency_key: &str,
    request_hash: &[u8],
) -> Result<Option<PostedTransaction>, FinanceError> {
    let existing = sqlx::query(
        "SELECT id, request_hash FROM financial_transactions \
         WHERE portfolio_id = $1 AND idempotency_key = $2",
    )
    .bind(portfolio_id)
    .bind(idempotency_key)
    .fetch_optional(&mut **transaction)
    .await?;
    let Some(existing) = existing else {
        return Ok(None);
    };

    let id: Uuid = existing.try_get("id")?;
    let stored_hash: Vec<u8> = existing.try_get("request_hash")?;
    if stored_hash != request_hash {
        return Err(FinanceError::IdempotencyConflict);
    }
    Ok(Some(PostedTransaction { id, replayed: true }))
}

impl ActivityTransaction<'_> {
    pub fn portfolio_id(&self) -> Uuid {
        self.portfolio_id
    }

    pub async fn position(
        &mut self,
        account_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Position, FinanceError> {
        let row = sqlx::query(
            "SELECT COALESCE(SUM(line.quantity_delta), 0)::NUMERIC AS quantity, \
                    COALESCE(SUM(line.reporting_amount) FILTER (WHERE entry.reporting_currency = portfolio.reporting_currency), 0)::NUMERIC AS cost_basis \
             FROM ledger_lines line \
             JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
             JOIN financial_transactions activity ON activity.id = entry.transaction_id \
             JOIN portfolios portfolio ON portfolio.id = activity.portfolio_id \
             WHERE activity.portfolio_id = $1 AND line.account_id = $2 \
               AND line.asset_id = $3 AND line.account_type = 'investment' \
             HAVING COALESCE(SUM(line.quantity_delta) FILTER (WHERE entry.reporting_currency <> portfolio.reporting_currency), 0) = 0",
        )
        .bind(self.portfolio_id)
        .bind(account_id)
        .bind(asset_id)
        .fetch_optional(&mut *self.transaction)
        .await?
        .ok_or(FinanceError::MissingReportingBasis)?;
        Ok(Position {
            quantity: row.try_get("quantity")?,
            cost_basis: row.try_get("cost_basis")?,
        })
    }

    pub async fn asset_quote_currency(
        &mut self,
        asset_id: Uuid,
    ) -> Result<Option<String>, FinanceError> {
        Ok(sqlx::query_scalar(
            "SELECT quote_currency::TEXT FROM assets WHERE portfolio_id = $1 AND id = $2",
        )
        .bind(self.portfolio_id)
        .bind(asset_id)
        .fetch_optional(&mut *self.transaction)
        .await?)
    }

    pub async fn latest_asset_activity_date(
        &mut self,
        account_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<NaiveDate>, FinanceError> {
        Ok(sqlx::query_scalar(
            "SELECT MAX(activity.activity_date) \
             FROM ledger_lines line \
             JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
             JOIN financial_transactions activity ON activity.id = entry.transaction_id \
             WHERE line.account_id = $1 AND line.asset_id = $2 \
               AND line.account_type = 'investment'",
        )
        .bind(account_id)
        .bind(asset_id)
        .fetch_one(&mut *self.transaction)
        .await?)
    }

    pub async fn post_journal(
        mut self,
        draft: JournalDraft,
    ) -> Result<PostedTransaction, FinanceError> {
        if draft.portfolio_id != self.portfolio_id
            || draft.idempotency_key != self.idempotency_key
            || draft.request_hash != self.request_hash
            || draft.lines.is_empty()
            || draft
                .lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>()
                != Decimal::ZERO
        {
            return Err(FinanceError::InvalidJournal);
        }

        ensure_lines_belong_to_portfolio(&mut self.transaction, &draft).await?;
        let transaction_id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO financial_transactions \
                (portfolio_id, account_id, transaction_type, activity_date, idempotency_key, \
                 request_hash, request_data, asset_id, reverses_transaction_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (portfolio_id, idempotency_key) DO NOTHING \
             RETURNING id",
        )
        .bind(draft.portfolio_id)
        .bind(draft.account_id)
        .bind(&draft.transaction_type)
        .bind(draft.activity_date)
        .bind(&draft.idempotency_key)
        .bind(&draft.request_hash)
        .bind(Json(draft.request_data))
        .bind(draft.asset_id)
        .bind(draft.reverses_transaction_id)
        .fetch_optional(&mut *self.transaction)
        .await?;
        let Some(transaction_id) = transaction_id else {
            let existing = idempotent_result(
                &mut self.transaction,
                draft.portfolio_id,
                &draft.idempotency_key,
                &draft.request_hash,
            )
            .await?;
            self.transaction.rollback().await?;
            return existing.ok_or(FinanceError::IdempotencyConflict);
        };

        if !draft.values.is_empty() {
            sqlx::query(
                "INSERT INTO transaction_values \
                    (transaction_id, quantity, unit_price, fees, amount, destination_amount, \
                     split_factor, currency, destination_currency) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(transaction_id)
            .bind(draft.values.quantity)
            .bind(draft.values.unit_price)
            .bind(draft.values.fees)
            .bind(draft.values.amount)
            .bind(draft.values.destination_amount)
            .bind(draft.values.split_factor)
            .bind(draft.values.currency)
            .bind(draft.values.destination_currency)
            .execute(&mut *self.transaction)
            .await?;
        }

        let entry_id: Uuid = sqlx::query_scalar(
            "INSERT INTO ledger_entries (transaction_id, reporting_currency) \
             VALUES ($1, $2) RETURNING id",
        )
        .bind(transaction_id)
        .bind(&draft.reporting_currency)
        .fetch_one(&mut *self.transaction)
        .await?;

        for (index, line) in draft.lines.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ledger_lines \
                    (ledger_entry_id, line_number, account_type, account_id, asset_id, currency, \
                     amount, reporting_amount, quantity_delta) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(entry_id)
            .bind(index as i16)
            .bind(ledger_account_name(line.account))
            .bind(line.account_id)
            .bind(line.asset_id)
            .bind(line.currency.code())
            .bind(line.amount)
            .bind(line.reporting_amount)
            .bind(line.quantity_delta)
            .execute(&mut *self.transaction)
            .await?;
        }

        for (index, fx) in draft.fx.iter().enumerate() {
            sqlx::query(
                "INSERT INTO transaction_fx \
                    (transaction_id, line_number, source_currency, reporting_currency, rate, source, observed_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(transaction_id)
            .bind(index as i16)
            .bind(&fx.source_currency)
            .bind(&draft.reporting_currency)
            .bind(fx.rate)
            .bind(&fx.source)
            .bind(fx.observed_at)
            .execute(&mut *self.transaction)
            .await?;
        }

        self.transaction.commit().await?;
        Ok(PostedTransaction {
            id: transaction_id,
            replayed: false,
        })
    }
}

pub async fn portfolio_reporting_currency(
    pool: &PgPool,
    portfolio_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT reporting_currency::TEXT FROM portfolios WHERE id = $1")
        .bind(portfolio_id)
        .fetch_optional(pool)
        .await
}

pub async fn create_account(
    pool: &PgPool,
    portfolio_id: Uuid,
    name: &str,
    account_type: &str,
    default_currency: &str,
) -> Result<Account, sqlx::Error> {
    sqlx::query_as::<_, Account>(
        "INSERT INTO accounts (portfolio_id, name, account_type, default_currency) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, name, account_type, default_currency::TEXT AS default_currency",
    )
    .bind(portfolio_id)
    .bind(name)
    .bind(account_type)
    .bind(default_currency)
    .fetch_one(pool)
    .await
}

pub async fn create_account_with_limit(
    pool: &PgPool,
    portfolio_id: Uuid,
    name: &str,
    account_type: &str,
    default_currency: &str,
    limit: i64,
) -> Result<Option<Account>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 1))")
        .bind(portfolio_id)
        .execute(&mut *transaction)
        .await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM accounts WHERE portfolio_id = $1")
        .bind(portfolio_id)
        .fetch_one(&mut *transaction)
        .await?;
    if count >= limit {
        transaction.rollback().await?;
        return Ok(None);
    }
    let account = sqlx::query_as::<_, Account>(
        "INSERT INTO accounts (portfolio_id, name, account_type, default_currency) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, name, account_type, default_currency::TEXT AS default_currency",
    )
    .bind(portfolio_id)
    .bind(name)
    .bind(account_type)
    .bind(default_currency)
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Some(account))
}

pub async fn list_accounts(pool: &PgPool, portfolio_id: Uuid) -> Result<Vec<Account>, sqlx::Error> {
    sqlx::query_as::<_, Account>(
        "SELECT id, name, account_type, default_currency::TEXT AS default_currency \
         FROM accounts WHERE portfolio_id = $1 ORDER BY created_at, id",
    )
    .bind(portfolio_id)
    .fetch_all(pool)
    .await
}

pub async fn create_asset(
    pool: &PgPool,
    portfolio_id: Uuid,
    symbol: &str,
    name: &str,
    asset_type: &str,
    quote_currency: &str,
) -> Result<Asset, sqlx::Error> {
    sqlx::query_as::<_, Asset>(
        "INSERT INTO assets (portfolio_id, symbol, name, asset_type, quote_currency) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, symbol, name, asset_type, quote_currency::TEXT AS quote_currency",
    )
    .bind(portfolio_id)
    .bind(symbol)
    .bind(name)
    .bind(asset_type)
    .bind(quote_currency)
    .fetch_one(pool)
    .await
}

pub async fn list_assets(pool: &PgPool, portfolio_id: Uuid) -> Result<Vec<Asset>, sqlx::Error> {
    sqlx::query_as::<_, Asset>(
        "SELECT id, symbol, name, asset_type, quote_currency::TEXT AS quote_currency \
         FROM assets WHERE portfolio_id = $1 ORDER BY symbol, id",
    )
    .bind(portfolio_id)
    .fetch_all(pool)
    .await
}

pub async fn position(
    pool: &PgPool,
    portfolio_id: Uuid,
    account_id: Uuid,
    asset_id: Uuid,
) -> Result<Position, sqlx::Error> {
    let row = sqlx::query(
        "SELECT COALESCE(SUM(line.quantity_delta), 0)::NUMERIC AS quantity, \
                COALESCE(SUM(line.reporting_amount) FILTER (WHERE entry.reporting_currency = portfolio.reporting_currency), 0)::NUMERIC AS cost_basis \
         FROM ledger_lines line \
         JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
         JOIN financial_transactions activity ON activity.id = entry.transaction_id \
         JOIN portfolios portfolio ON portfolio.id = activity.portfolio_id \
             WHERE activity.portfolio_id = $1 AND line.account_id = $2 \
           AND line.asset_id = $3 AND line.account_type = 'investment' \
             HAVING COALESCE(SUM(line.quantity_delta) FILTER (WHERE entry.reporting_currency <> portfolio.reporting_currency), 0) = 0",
    )
    .bind(portfolio_id)
    .bind(account_id)
    .bind(asset_id)
    .fetch_one(pool)
    .await?;

    Ok(Position {
        quantity: row.try_get("quantity")?,
        cost_basis: row.try_get("cost_basis")?,
    })
}

pub async fn list_positions(
    pool: &PgPool,
    portfolio_id: Uuid,
) -> Result<Vec<PositionBalance>, sqlx::Error> {
    sqlx::query_as::<_, PositionBalance>(include_str!("positions.sql"))
        .bind(portfolio_id)
        .fetch_all(pool)
        .await
}

pub async fn list_cash_balances(
    pool: &PgPool,
    portfolio_id: Uuid,
) -> Result<Vec<CashBalance>, sqlx::Error> {
    sqlx::query_as::<_, CashBalance>(
        "SELECT line.account_id, account.name AS account_name, line.currency::TEXT AS currency, \
                SUM(line.amount)::NUMERIC AS amount \
         FROM ledger_lines line \
         JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
         JOIN financial_transactions activity ON activity.id = entry.transaction_id \
         JOIN accounts account ON account.id = line.account_id \
         WHERE activity.portfolio_id = $1 AND line.account_type = 'cash' \
         GROUP BY line.account_id, account.name, line.currency \
         HAVING SUM(line.amount) <> 0 \
         ORDER BY account.name, line.currency",
    )
    .bind(portfolio_id)
    .fetch_all(pool)
    .await
}

pub async fn latest_asset_activity_date(
    pool: &PgPool,
    account_id: Uuid,
    asset_id: Uuid,
) -> Result<Option<NaiveDate>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT MAX(activity.activity_date) \
         FROM ledger_lines line \
         JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
         JOIN financial_transactions activity ON activity.id = entry.transaction_id \
         WHERE line.account_id = $1 AND line.asset_id = $2 \
           AND line.account_type = 'investment'",
    )
    .bind(account_id)
    .bind(asset_id)
    .fetch_one(pool)
    .await
}

pub async fn post_journal(
    pool: &PgPool,
    draft: JournalDraft,
) -> Result<PostedTransaction, FinanceError> {
    let account_ids: Vec<Uuid> = draft
        .lines
        .iter()
        .map(|line| line.account_id)
        .chain(std::iter::once(draft.account_id))
        .collect();
    match begin_activity(
        pool,
        draft.portfolio_id,
        &account_ids,
        &draft.idempotency_key,
        &draft.request_hash,
    )
    .await?
    {
        ActivityStart::Replay(existing) => Ok(existing),
        ActivityStart::Locked(activity) => activity.post_journal(draft).await,
    }
}

async fn ensure_lines_belong_to_portfolio(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    draft: &JournalDraft,
) -> Result<(), FinanceError> {
    let account_ids: Vec<Uuid> = draft
        .lines
        .iter()
        .map(|line| line.account_id)
        .chain(std::iter::once(draft.account_id))
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let expected_accounts = account_ids.len() as i64;
    let actual_accounts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM accounts WHERE portfolio_id = $1 AND id = ANY($2)",
    )
    .bind(draft.portfolio_id)
    .bind(&account_ids)
    .fetch_one(&mut **transaction)
    .await?;
    if actual_accounts != expected_accounts {
        return Err(FinanceError::Database(sqlx::Error::RowNotFound));
    }

    let asset_ids: Vec<Uuid> = draft
        .lines
        .iter()
        .filter_map(|line| line.asset_id)
        .chain(draft.asset_id)
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    if !asset_ids.is_empty() {
        let expected_assets = asset_ids.len() as i64;
        let actual_assets: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM assets WHERE portfolio_id = $1 AND id = ANY($2)",
        )
        .bind(draft.portfolio_id)
        .bind(&asset_ids)
        .fetch_one(&mut **transaction)
        .await?;
        if actual_assets != expected_assets {
            return Err(FinanceError::Database(sqlx::Error::RowNotFound));
        }
    }
    Ok(())
}

pub async fn load_reversal_source(
    pool: &PgPool,
    portfolio_id: Uuid,
    transaction_id: Uuid,
) -> Result<Option<ReversalSource>, sqlx::Error> {
    let header = sqlx::query(
        "SELECT activity.id, activity.account_id, activity.asset_id, activity.activity_date, \
                entry.reporting_currency::TEXT AS reporting_currency \
         FROM financial_transactions activity \
         JOIN ledger_entries entry ON entry.transaction_id = activity.id \
         WHERE activity.id = $1 AND activity.portfolio_id = $2 \
           AND activity.reverses_transaction_id IS NULL \
         FOR SHARE OF activity",
    )
    .bind(transaction_id)
    .bind(portfolio_id)
    .fetch_optional(pool)
    .await?;
    let Some(header) = header else {
        return Ok(None);
    };

    let id: Uuid = header.try_get("id")?;
    let lines = sqlx::query(
        "SELECT account_type, account_id, asset_id, currency::TEXT AS currency, amount, \
                reporting_amount, quantity_delta \
         FROM ledger_lines WHERE ledger_entry_id = \
           (SELECT id FROM ledger_entries WHERE transaction_id = $1) ORDER BY line_number",
    )
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| {
        Ok(LedgerLine {
            account: parse_ledger_account(row.try_get::<String, _>("account_type")?.as_str())?,
            account_id: row.try_get("account_id")?,
            asset_id: row.try_get("asset_id")?,
            currency: vestora_domain::Currency::new(row.try_get::<String, _>("currency")?)
                .map_err(|_| sqlx::Error::ColumnDecode {
                    index: "currency".to_owned(),
                    source: Box::new(std::io::Error::other("invalid currency in ledger")),
                })?,
            amount: row.try_get("amount")?,
            reporting_amount: row.try_get("reporting_amount")?,
            quantity_delta: row.try_get("quantity_delta")?,
        })
    })
    .collect::<Result<Vec<_>, sqlx::Error>>()?;

    Ok(Some(ReversalSource {
        id,
        account_id: header.try_get("account_id")?,
        asset_id: header.try_get("asset_id")?,
        activity_date: header.try_get("activity_date")?,
        reporting_currency: header.try_get("reporting_currency")?,
        lines,
    }))
}

pub async fn reversal_is_latest(pool: &PgPool, transaction_id: Uuid) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_lines original_line \
         JOIN ledger_entries original_entry ON original_entry.id = original_line.ledger_entry_id \
         JOIN financial_transactions original_activity ON original_activity.id = original_entry.transaction_id \
         WHERE original_activity.id = $1 AND EXISTS ( \
           SELECT 1 FROM ledger_lines later_line \
           JOIN ledger_entries later_entry ON later_entry.id = later_line.ledger_entry_id \
           JOIN financial_transactions later_activity ON later_activity.id = later_entry.transaction_id \
           WHERE later_activity.created_at > original_activity.created_at \
             AND later_line.account_id = original_line.account_id \
             AND later_line.account_type = original_line.account_type \
             AND later_line.currency = original_line.currency \
             AND later_line.asset_id IS NOT DISTINCT FROM original_line.asset_id \
         )",
    )
    .bind(transaction_id)
    .fetch_one(pool)
    .await?;
    Ok(count == 0)
}

fn ledger_account_name(account: vestora_domain::LedgerAccount) -> &'static str {
    match account {
        vestora_domain::LedgerAccount::Cash => "cash",
        vestora_domain::LedgerAccount::Investment => "investment",
        vestora_domain::LedgerAccount::Capital => "capital",
        vestora_domain::LedgerAccount::RealizedProfitAndLoss => "realized_profit_and_loss",
    }
}

fn parse_ledger_account(name: &str) -> Result<vestora_domain::LedgerAccount, sqlx::Error> {
    match name {
        "cash" => Ok(vestora_domain::LedgerAccount::Cash),
        "investment" => Ok(vestora_domain::LedgerAccount::Investment),
        "capital" => Ok(vestora_domain::LedgerAccount::Capital),
        "realized_profit_and_loss" => Ok(vestora_domain::LedgerAccount::RealizedProfitAndLoss),
        _ => Err(sqlx::Error::ColumnDecode {
            index: "account_type".to_owned(),
            source: Box::new(std::io::Error::other("unknown ledger account type")),
        }),
    }
}
