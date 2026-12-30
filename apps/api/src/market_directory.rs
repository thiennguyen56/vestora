//! Discover public OKX spot instruments. A failed refresh keeps the previous directory.
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Response {
    code: String,
    data: Vec<Instrument>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Instrument {
    inst_type: String,
    inst_id: String,
    inst_category: String,
    base_ccy: String,
    quote_ccy: String,
    state: String,
}

pub async fn sync(
    pool: &PgPool,
    client: &reqwest::Client,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let claim = sqlx::query("INSERT INTO instrument_sync VALUES ('OKX',now()) ON CONFLICT(source) DO UPDATE SET attempted_at=now() WHERE instrument_sync.attempted_at < now()-interval '1 hour'")
        .execute(pool).await?;
    if claim.rows_affected() == 0 {
        return Ok(());
    }
    let response: Response = client
        .get("https://www.okx.com/api/v5/public/instruments")
        .query(&[("instType", "SPOT")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if response.code != "0" {
        return Err("OKX rejected instrument discovery".into());
    }
    let mut directory = BTreeMap::new();
    for item in &response.data {
        if item.state != "live"
            || item.inst_type != "SPOT"
            || item.inst_id != format!("{}-{}", item.base_ccy, item.quote_ccy)
        {
            continue;
        }
        let symbol = &item.base_ccy;
        if symbol.is_empty()
            || symbol.len() > 24
            || !symbol
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            continue;
        }
        let entry = directory.entry(symbol).or_insert(item);
        if item.quote_ccy == "USDT" || (item.quote_ccy == "USDC" && entry.quote_ccy != "USDT") {
            *entry = item;
        }
    }
    if directory.is_empty() {
        return Err("OKX returned an empty spot directory".into());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE onboarding_instruments SET listed=false WHERE venue='OKX'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE market_instruments SET listed=false WHERE provider='OKX'")
        .execute(&mut *tx)
        .await?;
    for (symbol, item) in directory {
        let (kind, category) = match item.inst_category.as_str() {
            "3" => ("other", "Tokenized stock or ETF"),
            "1" | "4" => ("crypto", "Crypto"),
            _ => continue,
        };
        let pair = (symbol != "USDT" && matches!(item.quote_ccy.as_str(), "USDT" | "USDC"))
            .then(|| format!("{symbol}/{}", item.quote_ccy));
        if let Some(pair) = &pair {
            sqlx::query("INSERT INTO market_instruments(pair,provider,category) VALUES ($1,'OKX',$2) ON CONFLICT(pair) DO UPDATE SET provider='OKX',category=excluded.category,listed=true")
                .bind(pair).bind(category).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO onboarding_instruments VALUES ($1,$2,'OKX',$3,$4,'USD',$5,true) ON CONFLICT(instrument_id) DO UPDATE SET asset_type=excluded.asset_type, category=excluded.category,market_pair=excluded.market_pair,listed=true")
            .bind(format!("OKX:{symbol}")).bind(symbol).bind(kind).bind(category).bind(pair).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE assets a SET market_pair=i.market_pair FROM onboarding_instruments i WHERE i.instrument_id=a.instrument_id AND i.listed AND a.market_pair IS DISTINCT FROM i.market_pair").execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
