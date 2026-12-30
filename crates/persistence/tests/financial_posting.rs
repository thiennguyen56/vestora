use std::env;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;
use vestora_domain::{Currency, Position, Trade, TradeSide, apply_trade, reverse_journal};
use vestora_persistence::{
    ActivityStart, FinanceError, JournalDraft, TransactionFx, TransactionValues, begin_activity,
    connect, create_account, create_asset, create_portfolio, list_positions, load_reversal_source,
    migrate, resolve_user_id, reversal_is_latest,
};

fn d(value: &str) -> Decimal {
    value.parse().unwrap()
}

#[tokio::test]
async fn posting_is_atomic_replayable_and_updates_derived_positions() {
    let Ok(database_url) = env::var("VESTORA_TEST_DATABASE_URL") else {
        eprintln!("skipped: set VESTORA_TEST_DATABASE_URL to run the PostgreSQL posting test");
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
    let portfolio = create_portfolio(&pool, owner, "Posting test", "USD")
        .await
        .expect("portfolio is created");
    let account = create_account(&pool, portfolio.id, "Brokerage", "brokerage", "USD")
        .await
        .expect("account is created");
    let asset = create_asset(&pool, portfolio.id, "VST", "Vestora Test", "equity", "USD")
        .await
        .expect("asset is created");

    let request_hash = vec![7; 32];
    let request_data = json!({
        "type": "trade",
        "side": "buy",
        "quantity": "3",
        "unit_price": "10",
        "fees": "1"
    });
    let posting = apply_trade(
        account.id,
        asset.id,
        &Position::default(),
        &Trade {
            side: TradeSide::Buy,
            quantity: d("3"),
            unit_price: d("10"),
            fees: d("1"),
            currency: Currency::new("USD").unwrap(),
            fx_rate_to_reporting: d("1"),
        },
        &Currency::new("USD").unwrap(),
    )
    .unwrap();
    let draft = JournalDraft {
        portfolio_id: portfolio.id,
        account_id: account.id,
        asset_id: Some(asset.id),
        transaction_type: "buy".to_owned(),
        activity_date: NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
        idempotency_key: format!("purchase-{unique}"),
        request_hash: request_hash.clone(),
        request_data: request_data.clone(),
        reverses_transaction_id: None,
        reporting_currency: "USD".to_owned(),
        values: TransactionValues {
            quantity: Some(d("3")),
            unit_price: Some(d("10")),
            fees: Some(d("1")),
            currency: Some("USD".to_owned()),
            ..TransactionValues::default()
        },
        fx: vec![TransactionFx {
            source_currency: "USD".to_owned(),
            rate: d("1"),
            source: "same_currency".to_owned(),
            observed_at: NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
        }],
        lines: posting.lines,
    };

    let first = match begin_activity(
        &pool,
        portfolio.id,
        &[account.id],
        &draft.idempotency_key,
        &request_hash,
    )
    .await
    .unwrap()
    {
        ActivityStart::Locked(activity) => activity.post_journal(draft.clone()).await.unwrap(),
        ActivityStart::Replay(_) => panic!("first request must create a transaction"),
    };
    assert!(!first.replayed);

    let retry = begin_activity(
        &pool,
        portfolio.id,
        &[account.id],
        &draft.idempotency_key,
        &request_hash,
    )
    .await
    .unwrap();
    let replay = match retry {
        ActivityStart::Replay(existing) => existing,
        ActivityStart::Locked(_) => panic!("retry must return the original transaction"),
    };
    assert_eq!(replay.id, first.id);
    assert!(replay.replayed);

    let mismatch = begin_activity(
        &pool,
        portfolio.id,
        &[account.id],
        &draft.idempotency_key,
        &[8; 32],
    )
    .await;
    assert!(matches!(mismatch, Err(FinanceError::IdempotencyConflict)));

    let positions = list_positions(&pool, portfolio.id)
        .await
        .expect("derived positions can be read");
    assert_eq!(positions.len(), 1);
    assert_eq!(positions[0].quantity, d("3"));
    assert_eq!(positions[0].cost_basis, Some(d("31.00")));

    let balance: Decimal = sqlx::query_scalar(
        "SELECT SUM(line.reporting_amount) FROM ledger_lines line \
         JOIN ledger_entries entry ON entry.id = line.ledger_entry_id \
         WHERE entry.transaction_id = $1",
    )
    .bind(first.id)
    .fetch_one(&pool)
    .await
    .expect("journal can be inspected");
    assert_eq!(balance, Decimal::ZERO);

    let fx_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM transaction_fx WHERE transaction_id = $1")
            .bind(first.id)
            .fetch_one(&pool)
            .await
            .expect("transaction FX provenance is stored");
    assert_eq!(fx_count, 1);

    let values: (Decimal, Decimal, Decimal, String) = sqlx::query_as(
        "SELECT quantity, unit_price, fees, currency FROM transaction_values \
         WHERE transaction_id = $1",
    )
    .bind(first.id)
    .fetch_one(&pool)
    .await
    .expect("normalized financial values are stored");
    assert_eq!(values, (d("3"), d("10"), d("1"), "USD".to_owned()));

    assert!(
        reversal_is_latest(&pool, first.id)
            .await
            .expect("new activity can be reversed")
    );
    let source = load_reversal_source(&pool, portfolio.id, first.id)
        .await
        .expect("reversal source can be loaded")
        .expect("original transaction exists");
    let reversal_hash = vec![9; 32];
    let reversal = match begin_activity(
        &pool,
        portfolio.id,
        &[account.id],
        &format!("reverse-{unique}"),
        &reversal_hash,
    )
    .await
    .unwrap()
    {
        ActivityStart::Locked(activity) => activity
            .post_journal(JournalDraft {
                portfolio_id: portfolio.id,
                account_id: account.id,
                asset_id: Some(asset.id),
                transaction_type: "reversal".to_owned(),
                activity_date: NaiveDate::from_ymd_opt(2026, 12, 12).unwrap(),
                idempotency_key: format!("reverse-{unique}"),
                request_hash: reversal_hash,
                request_data: json!({ "type": "reversal", "transaction_id": first.id }),
                reverses_transaction_id: Some(first.id),
                reporting_currency: "USD".to_owned(),
                values: TransactionValues::default(),
                fx: Vec::new(),
                lines: reverse_journal(&source.lines).unwrap(),
            })
            .await
            .unwrap(),
        ActivityStart::Replay(_) => panic!("first reversal request must post"),
    };
    assert!(!reversal.replayed);
    assert!(
        !reversal_is_latest(&pool, first.id)
            .await
            .expect("a later reversal makes the original unavailable")
    );
    assert!(
        list_positions(&pool, portfolio.id)
            .await
            .expect("positions can be recalculated")
            .is_empty()
    );

    let mut cleanup = pool.begin().await.unwrap();
    sqlx::query(
        "DELETE FROM ledger_lines WHERE ledger_entry_id IN \
         (SELECT id FROM ledger_entries WHERE transaction_id IN \
          (SELECT id FROM financial_transactions WHERE portfolio_id = $1))",
    )
    .bind(portfolio.id)
    .execute(&mut *cleanup)
    .await
    .unwrap();
    sqlx::query(
        "DELETE FROM transaction_fx WHERE transaction_id IN \
                 (SELECT id FROM financial_transactions WHERE portfolio_id = $1)",
    )
    .bind(portfolio.id)
    .execute(&mut *cleanup)
    .await
    .unwrap();
    sqlx::query(
        "DELETE FROM ledger_entries WHERE transaction_id IN \
                 (SELECT id FROM financial_transactions WHERE portfolio_id = $1)",
    )
    .bind(portfolio.id)
    .execute(&mut *cleanup)
    .await
    .unwrap();
    sqlx::query(
        "DELETE FROM transaction_values WHERE transaction_id IN \
         (SELECT id FROM financial_transactions WHERE portfolio_id = $1)",
    )
    .bind(portfolio.id)
    .execute(&mut *cleanup)
    .await
    .unwrap();
    sqlx::query("DELETE FROM financial_transactions WHERE portfolio_id = $1")
        .bind(portfolio.id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM assets WHERE portfolio_id = $1")
        .bind(portfolio.id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM accounts WHERE portfolio_id = $1")
        .bind(portfolio.id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM portfolios WHERE id = $1")
        .bind(portfolio.id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM oidc_identities WHERE issuer = $1")
        .bind(&issuer)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}
