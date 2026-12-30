//! Use the listed securities directory for identity and the exchange for quote validation.
use serde::Deserialize;
use sqlx::PgPool;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListingPage {
    data: Vec<Listing>,
    total_elements: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    code: String,
    floor: String,
    status: String,
    #[serde(rename = "type")]
    kind: String,
    company_name: String,
}

pub async fn sync(
    pool: &PgPool,
    client: &reqwest::Client,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let claimed=sqlx::query("INSERT INTO instrument_sync VALUES ('Vietnam',now()) ON CONFLICT(source) DO UPDATE SET attempted_at=now() WHERE instrument_sync.attempted_at < now()-interval '1 day'").execute(pool).await?;
    if claimed.rows_affected() == 0 {
        return Ok(());
    }
    let mut rows = Vec::new();
    for kind in ["STOCK", "ETF"] {
        let page: ListingPage = client
            .get("https://api-finfo.vndirect.com.vn/v4/stocks")
            .query(&[
                ("q", format!("status:listed~type:{kind}")),
                ("size", "10000".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if page.data.is_empty() || page.data.len() != page.total_elements {
            return Err("Incomplete Vietnamese directory".into());
        }
        for item in page.data {
            let exchange = match item.floor.as_str() {
                "HOSE" => "HOSTC",
                "HNX" => "HASTC",
                "UPCOM" => "UPCOM",
                _ => continue,
            };
            if item.status != "listed"
                || item.kind != kind
                || item.code.is_empty()
                || item.code.len() > 24
                || !item
                    .code
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                continue;
            }
            let pair = if matches!(item.code.as_str(), "USD" | "USDT") {
                format!("VN:{}/VND", item.code)
            } else {
                format!("{}/VND", item.code)
            };
            rows.push(serde_json::json!({"pair":pair,"symbol": item.code,"venue":item.floor,"exchange":exchange,"name":item.company_name,"category":if kind=="ETF" {"Vietnamese ETF"} else {"Vietnamese equity"},"kind":if kind=="ETF" {"fund"} else {"equity"}}));
        }
    }
    let rows = serde_json::Value::Array(rows);
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE onboarding_instruments SET listed=false WHERE instrument_id LIKE 'FireAnt:%'",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE market_instruments SET listed=false WHERE provider='FireAnt'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO market_instruments(pair,provider,category,exchange) SELECT pair,'FireAnt',category,exchange FROM jsonb_to_recordset($1) r(pair text,symbol text,category text,exchange text)
        ON CONFLICT(pair) DO UPDATE SET category=excluded.category, exchange=excluded.exchange,listed=true").bind(&rows).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO onboarding_instruments(instrument_id,symbol,venue,asset_type,category,valuation_currency,market_pair,display_name)
        SELECT 'FireAnt:'||symbol||'/VND',symbol,venue,kind,category,'VND',pair,name FROM jsonb_to_recordset($1) r(pair text,symbol text,venue text,kind text,category text,name text)
        ON CONFLICT(instrument_id) DO UPDATE SET venue=excluded.venue,display_name=excluded.display_name,asset_type=excluded.asset_type,category=excluded.category,listed=true").bind(&rows).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
