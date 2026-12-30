//! Public quotes are independent of portfolio transactions and execution FX.
use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::value::RawValue;
use sqlx::PgPool;
use std::time::Duration;

#[derive(Clone, Copy)]
enum Feed<'a> {
    Binance(&'a str),
    Okx(&'a str),
    FireAnt(&'a str, &'a str),
    Tether,
    Dollar,
}

#[derive(Deserialize)]
struct Trade {
    price: String,
    time: i64,
}

#[derive(Deserialize)]
struct OkxResponse {
    code: String,
    data: [OkxTicker; 1],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OkxTicker {
    inst_type: String,
    inst_id: String,
    last: String,
    ts: String,
}

#[derive(Deserialize)]
struct Coin {
    tether: TetherPrice,
}

#[derive(Deserialize)]
struct TetherPrice {
    vnd: Box<RawValue>,
    last_updated_at: i64,
}

#[derive(Deserialize)]
struct Fx {
    base: String,
    quote: String,
    date: NaiveDate,
    rate: Box<RawValue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FireAntQuote {
    symbol: String,
    exchange: String,
    date: DateTime<Utc>,
    price_close: Box<RawValue>,
    price_current: Option<Box<RawValue>>,
    total_volume: Box<RawValue>,
}

fn intraday_session(now: DateTime<Utc>) -> bool {
    let local = now + chrono::Duration::hours(7);
    local.weekday().number_from_monday() <= 5
        && (540..885).contains(&(local.hour() * 60 + local.minute()))
}

// HOSE uses UTC+7 year round. Allow catch-up before the next morning's open.
fn close_session(now: DateTime<Utc>) -> Option<NaiveDate> {
    let local = now + chrono::Duration::hours(7);
    let day = match local.hour() * 60 + local.minute() {
        915.. => local.date_naive(), // 15:15
        0..540 => local.date_naive().pred_opt()?,
        _ => return None,
    };
    (day.weekday().number_from_monday() <= 5).then_some(day)
}

type Quote = (Decimal, DateTime<Utc>);

impl<'a> Feed<'a> {
    fn config(self) -> (&'a str, &'static str, i32) {
        match self {
            Self::Binance(pair) => (pair, "Binance", 15),
            Self::Okx(pair) => (pair, "OKX", 15),
            Self::FireAnt(pair, _) => (pair, "FireAnt", 1440),
            Self::Tether => ("USDT/VND", "CoinGecko", 30),
            Self::Dollar => ("USD/VND", "Frankfurter", 1440),
        }
    }

    fn parse(self, body: &str, now: DateTime<Utc>) -> Option<Quote> {
        let (price, time) = match self {
            Self::Binance(_) => {
                let [trade]: [Trade; 1] = serde_json::from_str(body).ok()?;
                (trade.price, DateTime::from_timestamp_millis(trade.time)?)
            }
            Self::Okx(pair) => {
                let response: OkxResponse = serde_json::from_str(body).ok()?;
                let [ticker] = response.data;
                if response.code != "0"
                    || ticker.inst_type != "SPOT"
                    || ticker.inst_id != pair.replace('/', "-")
                {
                    return None;
                }
                (
                    ticker.last,
                    DateTime::from_timestamp_millis(ticker.ts.parse().ok()?)?,
                )
            }
            Self::Tether => {
                let coin: Coin = serde_json::from_str(body).ok()?;
                (
                    coin.tether.vnd.get().to_owned(),
                    DateTime::from_timestamp(coin.tether.last_updated_at, 0)?,
                )
            }
            Self::FireAnt(_, exchange) => {
                let [q]: [FireAntQuote; 1] = serde_json::from_str(body).ok()?;
                let local = q.date + chrono::Duration::hours(7);
                if q.symbol
                    != self
                        .config()
                        .0
                        .trim_start_matches("VN:")
                        .strip_suffix("/VND")?
                    || q.exchange != exchange
                    || Decimal::from_str_exact(q.total_volume.get()).ok()? <= Decimal::ZERO
                {
                    return None;
                }
                let price = if intraday_session(now) {
                    if !intraday_session(q.date)
                        || local.date_naive() != (now + chrono::Duration::hours(7)).date_naive()
                        || now - q.date > chrono::Duration::minutes(45)
                    {
                        return None;
                    }
                    q.price_current?
                } else {
                    if local.date_naive() != close_session(now)?
                        || local.hour() * 60 + local.minute()
                            < if exchange == "UPCOM" { 900 } else { 885 }
                    {
                        return None;
                    }
                    q.price_close
                };
                (price.get().to_owned(), q.date)
            }
            Self::Dollar => {
                let fx: Fx = serde_json::from_str(body).ok()?;
                if fx.base != "USD" || fx.quote != "VND" {
                    return None;
                }
                (
                    fx.rate.get().to_owned(),
                    fx.date.and_hms_opt(0, 0, 0)?.and_utc(),
                )
            }
        };
        let price = Decimal::from_str_exact(&price).ok()?;
        (price > Decimal::ZERO && time <= now).then_some((price, time))
    }

    async fn fetch(self, client: &reqwest::Client, intraday: bool) -> Result<Quote, &'static str> {
        let request = match self {
            Self::Binance(_) => {
                let symbol = self.config().0.replace('/', "");
                client.get(format!(
                    "https://data-api.binance.vision/api/v3/trades?symbol={symbol}&limit=1"
                ))
            }
            Self::Okx(pair) => client
                .get("https://www.okx.com/api/v5/market/ticker")
                .query(&[("instId", pair.replace('/', "-"))]),
            Self::Tether => {
                let req = client.get("https://api.coingecko.com/api/v3/simple/price?ids=tether&vs_currencies=vnd&include_last_updated_at=true");
                match std::env::var("COINGECKO_DEMO_KEY") {
                    Ok(key) if !key.is_empty() => req.header("x-cg-demo-api-key", key),
                    _ => req,
                }
            }
            Self::FireAnt(..) => {
                let symbol = self
                    .config()
                    .0
                    .trim_start_matches("VN:")
                    .trim_end_matches("/VND");
                client
                    .get("https://www.fireant.vn/api/Data/Markets/Quotes")
                    .query(&[("symbols", symbol)])
            }
            Self::Dollar => client.get("https://api.frankfurter.dev/v2/rate/USD/VND"),
        };
        let response = request.send().await.map_err(|_| "Connection failed")?;
        if response.status() == 429 {
            return Err("Rate limited");
        }
        let body = response
            .error_for_status()
            .map_err(|_| "Provider unavailable")?
            .text()
            .await
            .map_err(|_| "Unreadable response")?;
        let now = Utc::now();
        if matches!(self, Self::FireAnt(..)) && intraday != intraday_session(now) {
            return Err("Session changed");
        }
        self.parse(&body, now).ok_or(match self {
            _ if intraday => "No recent trade",
            Self::FireAnt(..) => "No valid session close",
            _ => "Invalid quote",
        })
    }

    async fn sync(
        self,
        pool: &PgPool,
        client: &reqwest::Client,
        manual: bool,
    ) -> Result<(), sqlx::Error> {
        let (pair, provider, minutes) = self.config();
        let etf = matches!(self, Self::FireAnt(..));
        let now = Utc::now();
        let intraday = etf && intraday_session(now);
        let (provider, minutes) = if intraday {
            ("FireAnt intraday", 15)
        } else {
            (provider, minutes)
        };
        if etf && !intraday {
            let Some(day) = close_session(now) else {
                return Ok(());
            };
            let saved: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT FROM market_quotes
                WHERE provider='FireAnt' AND pair=$1
                AND (observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date=$2)",
            )
            .bind(pair)
            .bind(day)
            .fetch_one(pool)
            .await?;
            if saved {
                return Ok(());
            }
        }
        // Claim in one statement. No DB connection is held during network I/O.
        let claimed = sqlx::query(
            "INSERT INTO market_fetches VALUES ($1,now(),'Fetching')
            ON CONFLICT (pair) DO UPDATE SET attempted_at=now(),status='Fetching'
            WHERE market_fetches.attempted_at <= now() - make_interval(mins =>
              CASE WHEN $2 THEN 1 WHEN $4 THEN 30
                   WHEN market_fetches.status='OK' THEN $3 ELSE 5 END)",
        )
        .bind(pair)
        .bind(manual)
        .bind(minutes)
        .bind(etf && !intraday)
        .execute(pool)
        .await?;
        if claimed.rows_affected() == 0 {
            return Ok(());
        }
        let status = match self.fetch(client, intraday).await {
            Ok((price, time)) => {
                sqlx::query(
                    "INSERT INTO market_quotes(pair,provider,price,observed_at)
                    VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
                )
                .bind(pair)
                .bind(provider)
                .bind(price)
                .bind(time)
                .execute(pool)
                .await?;
                "OK"
            }
            Err(reason) => {
                tracing::warn!(pair, provider, reason, "market refresh failed");
                reason
            }
        };
        sqlx::query("UPDATE market_fetches SET status=$2 WHERE pair=$1")
            .bind(pair)
            .bind(status)
            .execute(pool)
            .await?;
        Ok(())
    }
}

pub async fn refresh(pool: &PgPool, manual: bool) -> Result<(), sqlx::Error> {
    let client = reqwest::Client::builder()
        .user_agent(concat!(
            "Vestora/",
            env!("CARGO_PKG_VERSION"),
            " (personal portfolio tracker)"
        ))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| sqlx::Error::Protocol("market client unavailable".into()))?;

    if let Err(error) = crate::market_directory::sync(pool, &client).await {
        tracing::warn!(%error, "Instrument discovery failed");
    }
    if let Err(error) = crate::vietnam_directory::sync(pool, &client).await {
        tracing::warn!(%error, "Vietnamese instrument discovery failed");
    }
    let instruments: Vec<(String, String, String)> =
        sqlx::query_as("SELECT provider,pair,coalesce(exchange,'') FROM market_instruments i WHERE listed AND (auto_asset_type IS NOT NULL OR EXISTS (SELECT FROM assets a WHERE a.market_pair=i.pair OR (i.pair='USDC/USDT' AND a.market_pair LIKE '%/USDC'))) ORDER BY pair")
            .fetch_all(pool)
            .await?;
    for (provider, pair, exchange) in &instruments {
        let feed = match provider.as_str() {
            "Binance" => Feed::Binance(pair),
            "OKX" => Feed::Okx(pair),
            "FireAnt" => Feed::FireAnt(pair, exchange),
            _ => continue,
        };
        feed.sync(pool, &client, manual).await?;
    }
    Feed::Tether.sync(pool, &client, manual).await?;
    Feed::Dollar.sync(pool, &client, manual).await
}

pub async fn schedule(pool: PgPool) {
    loop {
        if let Err(error) = refresh(&pool, false).await {
            tracing::error!(%error,"market sync failed");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn okx_requires_the_exact_spot_instrument() {
        let body = r#"{"code":"0","data":[{"instType":"SPOT","instId":"XSPY-USDT","last":"730.36","ts":"1798025114368"}]}"#;
        let now = DateTime::from_timestamp_millis(1798025114368).unwrap();
        assert_eq!(
            Feed::Okx("XSPY/USDT").parse(body, now),
            Some((Decimal::new(73036, 2), now))
        );
        for (key, wrong) in [
            ("SPOT", "SWAP"),
            ("XSPY", "SPYX"),
            ("730.36", "0"),
            ("1798025114368", "1798025114369"),
            (r#""0""#, r#""1""#),
        ] {
            assert!(
                Feed::Okx("XSPY/USDT")
                    .parse(&body.replace(key, wrong), now)
                    .is_none()
            );
        }
    }

    #[test]
    fn intraday_price_never_becomes_a_close() {
        let tick = r#"[{"Symbol":"E1VFVN30","Exchange":"HOSTC","Date":"2026-12-23T06:12:00Z","PriceClose":1,"PriceCurrent":30240,"TotalVolume":10}]"#;
        let now = "2026-12-23T06:15:00Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(
            Feed::FireAnt("E1VFVN30/VND", "HOSTC")
                .parse(tick, now)
                .unwrap()
                .0,
            Decimal::from(30240)
        );
        assert!(
            Feed::FireAnt("E1VFVN30/VND", "HOSTC")
                .parse(tick, now + chrono::Duration::minutes(46))
                .is_none()
        );
        assert!(
            Feed::FireAnt("E1VFVN30/VND", "HOSTC")
                .parse(tick, now + chrono::Duration::hours(2))
                .is_none()
        );
    }

    #[test]
    fn fireant_requires_a_traded_close_for_the_target_session() {
        let tick = r#"[{"Symbol":"FUEVFVND","Exchange":"HOSTC","Date":"2026-12-23T07:45:03.74Z","PriceClose":28100.0,"TotalVolume":91000.0}]"#;
        let now = "2026-12-23T08:15:00Z".parse::<DateTime<Utc>>().unwrap();
        let parse = |body: &str, at| Feed::FireAnt("FUEVFVND/VND", "HOSTC").parse(body, at);
        assert_eq!(parse(tick, now).unwrap().0, Decimal::from(28100));
        assert!(
            Feed::FireAnt("E1VFVN30/VND", "HOSTC")
                .parse(tick, now)
                .is_none()
        );
        for bad in [
            tick.replace("07:45", "07:44"),
            tick.replace("12-23", "12-22"),
            tick.replace("91000", "0"),
            tick.replace("28100", "0"),
            tick.replace("HOSTC", "HNX"),
        ] {
            assert!(parse(&bad, now).is_none());
        }
        assert!(parse(tick, now - chrono::Duration::seconds(1)).is_none());
        assert!(parse(tick, now + chrono::Duration::hours(16)).is_some());
        assert!(parse(tick, now + chrono::Duration::days(1)).is_none());
        assert!(close_session(now + chrono::Duration::days(3)).is_none());
    }

    #[test]
    fn preserves_decimal_and_trade_time() {
        let body = r#"[{"price":"123.123456789123456789","time":1700000000123}]"#;
        let (price, time) = Feed::Binance("BTC/USDT").parse(body, Utc::now()).unwrap();
        assert_eq!(price.to_string(), "123.123456789123456789");
        assert_eq!(time.timestamp_millis(), 1700000000123);
        let coin = r#"{"tether":{"vnd":26000.123456789123456789,"last_updated_at":1700000000}}"#;
        assert_eq!(
            Feed::Tether.parse(coin, Utc::now()).unwrap().0.to_string(),
            "26000.123456789123456789"
        );
    }

    #[test]
    fn rejects_wrong_direction_future_or_nonpositive_rates() {
        let body = r#"{"base":"USD","quote":"VND","rate":26123.4,"date":"2025-01-01"}"#;
        let now = Utc::now();
        assert_eq!(
            Feed::Dollar.parse(body, now).unwrap().0.to_string(),
            "26123.4"
        );
        for invalid in [
            body.replace("USD", "EUR"),
            body.replace("2025", "2099"),
            body.replace("26123.4", "0"),
            body.replace("26123.4", "-5"),
        ] {
            assert!(Feed::Dollar.parse(&invalid, now).is_none());
        }
        assert!(Feed::Binance("BNB/USDT").parse("[]", now).is_none());
    }
}
