use std::env;

use uuid::Uuid;
use vestora_persistence::{
    connect, create_portfolio, find_portfolio, list_portfolios, migrate, resolve_user_id,
};

#[tokio::test]
async fn identities_are_stable_and_portfolios_are_owner_scoped() {
    let Ok(database_url) = env::var("VESTORA_TEST_DATABASE_URL") else {
        eprintln!("skipped: set VESTORA_TEST_DATABASE_URL to run the PostgreSQL ownership test");
        return;
    };

    let pool = connect(&database_url).await.expect("database connects");
    migrate(&pool).await.expect("migrations apply");

    let unique = Uuid::new_v4();
    let issuer = format!("https://{unique}.auth0.test/");
    let subject_a = format!("auth0|{unique}-a");
    let subject_b = format!("auth0|{unique}-b");
    let owner_a = resolve_user_id(&pool, &issuer, &subject_a)
        .await
        .expect("first login creates a user");
    let owner_a_again = resolve_user_id(&pool, &issuer, &subject_a)
        .await
        .expect("repeat login finds the same user");
    let owner_b = resolve_user_id(&pool, &issuer, &subject_b)
        .await
        .expect("second identity gets its own user");

    assert_eq!(owner_a, owner_a_again);
    assert_ne!(owner_a, owner_b);

    let portfolio_a = create_portfolio(&pool, owner_a, "A's portfolio", "USD")
        .await
        .expect("owner A can create a portfolio");
    let portfolio_b = create_portfolio(&pool, owner_b, "B's portfolio", "USD")
        .await
        .expect("owner B can create a portfolio");

    let owner_a_portfolios = list_portfolios(&pool, owner_a)
        .await
        .expect("owner A can list portfolios");
    assert_eq!(owner_a_portfolios.len(), 1);
    assert_eq!(owner_a_portfolios[0].id, portfolio_a.id);
    assert!(
        find_portfolio(&pool, owner_a, portfolio_b.id)
            .await
            .expect("owner-scoped lookup succeeds")
            .is_none()
    );
    assert!(
        find_portfolio(&pool, owner_b, portfolio_a.id)
            .await
            .expect("owner-scoped lookup succeeds")
            .is_none()
    );
    assert!(
        find_portfolio(&pool, owner_b, portfolio_b.id)
            .await
            .expect("owner-scoped lookup succeeds")
            .is_some()
    );

    sqlx::query("DELETE FROM portfolios WHERE owner_id = ANY($1)")
        .bind(vec![owner_a, owner_b])
        .execute(&pool)
        .await
        .expect("test portfolios are removed");
    sqlx::query("DELETE FROM oidc_identities WHERE issuer = $1")
        .bind(&issuer)
        .execute(&pool)
        .await
        .expect("test identities are removed");
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![owner_a, owner_b])
        .execute(&pool)
        .await
        .expect("test users are removed");
}
