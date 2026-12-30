use vestora_persistence::{connect, migrate};

#[tokio::test]
async fn crypto_prices_require_fresh_rates_and_preserve_history() {
    let Ok(url) = std::env::var("VESTORA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = connect(&url).await.unwrap();
    migrate(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM market_quotes")
        .execute(&mut *tx)
        .await
        .unwrap();
    let insert = "INSERT INTO market_quotes(pair,provider,price,observed_at) VALUES
        ('XSPY/USDT','OKX',700,now()),('BTC/USDT','Binance',50,now()),('USDT/VND','fixture',26000,now())
        ON CONFLICT DO NOTHING";
    for count in [3, 0] {
        assert_eq!(
            sqlx::query(insert)
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            count
        );
    }
    for (age, expected) in [("6 days", 0), ("1 day", 1)] {
        let before: i64 = sqlx::query_scalar("SELECT count(*) FROM crypto_prices")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(before, 0);
        sqlx::query(
            "INSERT INTO market_quotes(pair,provider,price,observed_at)
            VALUES ('USD/VND','fixture',25000,now()-$1::text::interval)",
        )
        .bind(age)
        .execute(&mut *tx)
        .await
        .unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM crypto_prices WHERE (symbol='BTC' AND usd=52 AND vnd=1300000)
             OR (symbol='XSPY' AND usd=728 AND vnd=18200000)",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(count, 2 * expected);
    }
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn one_fireant_close_per_symbol_per_vietnam_date() {
    let Ok(url) = std::env::var("VESTORA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = connect(&url).await.unwrap();
    migrate(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    let result = sqlx::query(
        "INSERT INTO market_quotes(pair,provider,price,observed_at) VALUES
        ('FUEVFVND/VND','FireAnt',28000,'2025-01-02 08:00:00Z'),
        ('FUEVFVND/VND','FireAnt',28100,'2025-01-02 08:30:00Z'),
        ('E1VFVN30/VND','FireAnt',30000,'2025-01-02 08:30:00Z'),
        ('FUEVFVND/VND','FireAnt',28200,'2025-01-03 08:00:00Z')
        ON CONFLICT DO NOTHING",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(result.rows_affected(), 3);
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn usdc_quoted_asset_requires_a_fresh_bridge() {
    let Ok(url) = std::env::var("VESTORA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = connect(&url).await.unwrap();
    migrate(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM market_quotes")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO market_instruments(pair,provider,category) VALUES ('EURC/USDC','OKX','Crypto')").execute(&mut *tx).await.unwrap();
    sqlx::query(
        "INSERT INTO market_quotes(pair,provider,price,observed_at) VALUES
       ('EURC/USDC','OKX',1.2,now()),('USDC/USDT','OKX',1.01,now()-interval '1 day'),
       ('USD/VND','Frankfurter',25000,now()),('USDT/VND','CoinGecko',26000,now())",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let count = "SELECT count(*) FROM crypto_prices WHERE symbol='EURC' AND vnd=31512";
    assert_eq!(
        sqlx::query_scalar::<_, i64>(count)
            .fetch_one(&mut *tx)
            .await
            .unwrap(),
        0
    );
    sqlx::query("INSERT INTO market_quotes(pair,provider,price,observed_at) VALUES ('USDC/USDT','OKX',1.01,now())").execute(&mut *tx).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(count)
            .fetch_one(&mut *tx)
            .await
            .unwrap(),
        1
    );
    tx.rollback().await.unwrap();
}
