use std::env;

use uuid::Uuid;
use vestora_persistence::{
    MAX_ACCOUNTS_PER_PORTFOLIO, MAX_PORTFOLIOS_PER_USER, connect, create_account_with_limit,
    create_portfolio_with_limit, migrate, resolve_user_id,
};

#[tokio::test]
async fn portfolio_and_account_caps_hold_under_concurrent_creation() {
    let Ok(database_url) = env::var("VESTORA_TEST_DATABASE_URL") else {
        eprintln!(
            "skipped: set VESTORA_TEST_DATABASE_URL to run the PostgreSQL resource-limit test"
        );
        return;
    };

    let pool = connect(&database_url).await.expect("database connects");
    migrate(&pool).await.expect("migrations apply");

    let unique = Uuid::new_v4();
    let issuer = format!("https://{unique}.auth0.test/");
    let subject = format!("auth0|{unique}");
    let owner = resolve_user_id(&pool, &issuer, &subject)
        .await
        .expect("test identity is created");

    for index in 0..MAX_PORTFOLIOS_PER_USER - 1 {
        create_portfolio_with_limit(
            &pool,
            owner,
            &format!("Portfolio {index}"),
            "USD",
            MAX_PORTFOLIOS_PER_USER,
        )
        .await
        .expect("portfolio creation succeeds")
        .expect("capacity remains below the limit");
    }

    let (portfolio_a, portfolio_b) = tokio::join!(
        create_portfolio_with_limit(&pool, owner, "Portfolio A", "USD", MAX_PORTFOLIOS_PER_USER),
        create_portfolio_with_limit(&pool, owner, "Portfolio B", "USD", MAX_PORTFOLIOS_PER_USER),
    );
    let created = [
        portfolio_a.expect("first request succeeds"),
        portfolio_b.expect("second request succeeds"),
    ];
    assert_eq!(
        created
            .iter()
            .filter(|portfolio| portfolio.is_some())
            .count(),
        1
    );
    let portfolio = created
        .into_iter()
        .flatten()
        .next()
        .expect("one portfolio was created");

    for index in 0..MAX_ACCOUNTS_PER_PORTFOLIO - 1 {
        create_account_with_limit(
            &pool,
            portfolio.id,
            &format!("Account {index}"),
            "brokerage",
            "USD",
            MAX_ACCOUNTS_PER_PORTFOLIO,
        )
        .await
        .expect("account creation succeeds")
        .expect("capacity remains below the limit");
    }

    let (account_a, account_b) = tokio::join!(
        create_account_with_limit(
            &pool,
            portfolio.id,
            "Account A",
            "brokerage",
            "USD",
            MAX_ACCOUNTS_PER_PORTFOLIO,
        ),
        create_account_with_limit(
            &pool,
            portfolio.id,
            "Account B",
            "brokerage",
            "USD",
            MAX_ACCOUNTS_PER_PORTFOLIO,
        ),
    );
    assert_eq!(
        [
            account_a.expect("first request succeeds"),
            account_b.expect("second request succeeds")
        ]
        .iter()
        .filter(|account| account.is_some())
        .count(),
        1
    );

    sqlx::query("DELETE FROM accounts WHERE portfolio_id IN (SELECT id FROM portfolios WHERE owner_id = $1)")
        .bind(owner)
        .execute(&pool)
        .await
        .expect("test accounts are removed");
    sqlx::query("DELETE FROM portfolios WHERE owner_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .expect("test portfolios and accounts are removed");
    sqlx::query("DELETE FROM oidc_identities WHERE issuer = $1")
        .bind(&issuer)
        .execute(&pool)
        .await
        .expect("test identity is removed");
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .expect("test user is removed");
}
