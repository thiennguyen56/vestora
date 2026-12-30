use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

mod finance;
mod portfolio;

pub use finance::{
    Account, ActivityStart, ActivityTransaction, Asset, CashBalance, FinanceError, JournalDraft,
    PositionBalance, PostedTransaction, ReversalSource, TransactionFx, TransactionSummary,
    TransactionValues, begin_activity, create_account, create_account_with_limit, create_asset,
    latest_asset_activity_date, list_accounts, list_assets, list_cash_balances, list_positions,
    load_reversal_source, portfolio_reporting_currency, position, post_journal, reversal_is_latest,
};
pub use portfolio::Portfolio;

pub const MAX_PORTFOLIOS_PER_USER: i64 = 10;
pub const MAX_ACCOUNTS_PER_PORTFOLIO: i64 = 50;

pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
}

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

pub async fn resolve_user_id(
    pool: &PgPool,
    issuer: &str,
    subject: &str,
) -> Result<Uuid, sqlx::Error> {
    if let Some(user_id) =
        sqlx::query_scalar("SELECT user_id FROM oidc_identities WHERE issuer = $1 AND subject = $2")
            .bind(issuer)
            .bind(subject)
            .fetch_optional(pool)
            .await?
    {
        return Ok(user_id);
    }

    let mut transaction = pool.begin().await?;
    let new_user_id: Uuid = sqlx::query_scalar("INSERT INTO users DEFAULT VALUES RETURNING id")
        .fetch_one(&mut *transaction)
        .await?;

    let inserted_user_id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO oidc_identities (user_id, issuer, subject) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (issuer, subject) DO NOTHING \
         RETURNING user_id",
    )
    .bind(new_user_id)
    .bind(issuer)
    .bind(subject)
    .fetch_optional(&mut *transaction)
    .await?;

    if let Some(user_id) = inserted_user_id {
        transaction.commit().await?;
        return Ok(user_id);
    }

    transaction.rollback().await?;
    sqlx::query_scalar("SELECT user_id FROM oidc_identities WHERE issuer = $1 AND subject = $2")
        .bind(issuer)
        .bind(subject)
        .fetch_one(pool)
        .await
}

pub async fn list_portfolios(pool: &PgPool, owner_id: Uuid) -> Result<Vec<Portfolio>, sqlx::Error> {
    sqlx::query_as::<_, Portfolio>(
        "SELECT id, name, reporting_currency FROM portfolios \
         WHERE owner_id = $1 ORDER BY created_at, id",
    )
    .bind(owner_id)
    .fetch_all(pool)
    .await
}

pub async fn find_portfolio(
    pool: &PgPool,
    owner_id: Uuid,
    portfolio_id: Uuid,
) -> Result<Option<Portfolio>, sqlx::Error> {
    sqlx::query_as::<_, Portfolio>(
        "SELECT id, name, reporting_currency FROM portfolios \
         WHERE id = $1 AND owner_id = $2",
    )
    .bind(portfolio_id)
    .bind(owner_id)
    .fetch_optional(pool)
    .await
}

pub async fn create_portfolio(
    pool: &PgPool,
    owner_id: Uuid,
    name: &str,
    reporting_currency: &str,
) -> Result<Portfolio, sqlx::Error> {
    sqlx::query_as::<_, Portfolio>(
        "INSERT INTO portfolios (owner_id, name, reporting_currency) \
         VALUES ($1, $2, $3) \
         RETURNING id, name, reporting_currency",
    )
    .bind(owner_id)
    .bind(name)
    .bind(reporting_currency)
    .fetch_one(pool)
    .await
}

pub async fn create_portfolio_with_limit(
    pool: &PgPool,
    owner_id: Uuid,
    name: &str,
    reporting_currency: &str,
    limit: i64,
) -> Result<Option<Portfolio>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(owner_id)
        .execute(&mut *transaction)
        .await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM portfolios WHERE owner_id = $1")
        .bind(owner_id)
        .fetch_one(&mut *transaction)
        .await?;
    if count >= limit {
        transaction.rollback().await?;
        return Ok(None);
    }
    let portfolio = sqlx::query_as::<_, Portfolio>(
        "INSERT INTO portfolios (owner_id, name, reporting_currency) \
         VALUES ($1, $2, $3) \
         RETURNING id, name, reporting_currency",
    )
    .bind(owner_id)
    .bind(name)
    .bind(reporting_currency)
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Some(portfolio))
}
