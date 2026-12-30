# Market data

Open **Market data** to inspect the latest public quotes, see failed checks or refresh prices. The API server fetches catalog instruments and two conversion rates. The initial configuration appears below. It sends no portfolio identifiers, holdings or user credentials to providers.

| Pair | Source | Target interval | Stale after |
| --- | --- | --- | --- |
| BTC/USDT and BNB/USDT | OKX spot ticker after discovery | 15 minutes | 45 minutes |
| XSPY/USDT | [OKX spot ticker](https://www.okx.com/api/v5/market/ticker?instId=XSPY-USDT) | 15 minutes | 45 minutes |
| USDT/VND | [CoinGecko simple price](https://docs.coingecko.com/reference/simple-price) | 30 minutes | 90 minutes |
| FUEVFVND/VND and E1VFVN30/VND | [FireAnt](https://www.fireant.vn/api/Data/Markets/Quotes?symbols=FUEVFVND) | After market close | 5 days |
| USD/VND | [Frankfurter v2](https://frankfurter.dev/) | 24 hours | 5 days from the published date |

Compose enables background refresh by default. Set MARKET_SYNC=false to disable the scheduler. Direct API runs require MARKET_SYNC=true to enable it. COINGECKO_DEMO_KEY optionally supplies a server-side demo key. Recreate the API container after changing environment variables.

GET /api/portfolios/{portfolio_id}/market-quotes returns the last attempt status and latest available quote per attempted pair. POST to the same path requests refresh and returns 204 when processed. Check GET for individual failures. Both routes require an authenticated owner. Attempts share a PostgreSQL cooldown of one minute per pair across users. Background jobs retry failures after five minutes. Successful observations accumulate in market_quotes, with repeated identical observations ignored. No historical backfill runs.

## Valuation rules

On **Assets**, search by symbol, venue or category and select an instrument. The server accepts an active instrument ID and derives the asset attributes. OKX discovery refreshes hourly and retains the last successful catalog on a provider error. Delisted instruments are hidden from onboarding. The scheduler polls configured baseline feeds and portfolio-linked instruments. Public OKX spot data requires no trading credentials. USDT uses the USDT/VND reference directly. USDC-quoted instruments also require a fresh OKX USDC/USDT conversion quote. Vietnamese stocks and ETFs come from the VNDIRECT listed securities directory for HOSE, HNX and UPCoM, refreshed daily. FireAnt provides dated prices for linked instruments when trading data is available. TCBF and VCBFFIF use manual valuations.

Multiply USDT per coin by VND per USDT. Divide by VND per USD for USD valuation. PostgreSQL uses numeric arithmetic and rounds derived unit prices to 12 decimal places. The three latest inputs must all be fresh. These are asynchronous indicative prices. CoinGecko does not reproduce the user's P2P execution rate. Frankfurter publishes dates, stored at UTC midnight.

The latest eligible date wins, with manual prices preferred on a tie. Prices before a position's last activity are excluded. A failed check leaves earlier observations available until stale. Manual observations remain available with their date. A missing eligible price leaves the position and portfolio market values incomplete. Market refresh never rewrites historical costs, journals or workbook FX.

## Remaining coverage

[SSI FastConnect](https://developers.ssi.com.vn/en/docs/faq/service-overview) requires an SSI trading account for registration. Verify E1VFVN30 and FUEVFVND symbol access and historical coverage with an authorized account. Ordinary SPY remains manual. SSI is an alternative for historical ETF data. For TCBF and VCBF-FIF use the manager's published NAV per unit and valuation date. Automated historical NAV access remains unverified.

## Vietnamese holdings

On weekdays from 09:00 until 14:45 Vietnam time, the scheduler checks FireAnt PriceCurrent every 15 minutes for traded quotes no older than 45 minutes. These observations use a separate “FireAnt intraday” provider label. They are excluded from close history. When a quote expires, the last eligible close can appear again with its date. The visible Holdings page reloads from PostgreSQL every minute.

VND positions use quantity times the unit quote. USD positions use the latest fresh Frankfurter rate for display in VND. ETF VND values remain available when USD conversion is unavailable. Market totals are computed independently per currency, only when all positions are priced.

## Vietnamese stock and ETF daily closes

With MARKET_SYNC=true, the API checks FireAnt for linked Vietnamese stocks and ETFs starting at 15:15 Asia/Ho_Chi_Minh on weekdays. Keep the API and PostgreSQL running. Both background and button refresh honor the same time window. Failed sessions retry every 30 minutes until 09:00 the following morning. An outage beyond this window leaves a gap.

A quote must match the requested symbol, configured exchange and target session date, have positive volume and PriceClose, and carry a nonfuture timestamp at or after 14:45 local time (15:00 on UPCoM). PriceClose alone is insufficient because FireAnt also fills it during trading. FireAnt is a third-party feed without a verified finality flag. Holidays rely on the absence of a fresh traded quote. The first qualifying observation wins. A unique index prevents duplicates. Manual prices on the same date override that close in holdings while retaining the source snapshot.

GET /api/portfolios/{portfolio_id}/daily-closes shows the latest 60 public snapshots for the portfolio’s instruments. PostgreSQL retains all dates. Each snapshot is a VND unit price, independent of quantities and historical FX. Holdings use the latest eligible close and current Frankfurter reference for USD valuation. A missing FX rate cannot prevent VND snapshot collection.
