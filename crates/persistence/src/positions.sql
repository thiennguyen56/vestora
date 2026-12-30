-- Historical reporting basis always comes from the full journal, including reversals.
WITH RECURSIVE movements AS (
    SELECT l.account_id, l.asset_id, l.quantity_delta, l.reporting_amount, e.reporting_currency,
           t.id, t.transaction_type, t.activity_date, t.created_at
    FROM ledger_lines l
    JOIN ledger_entries e ON e.id = l.ledger_entry_id
    JOIN financial_transactions t ON t.id = e.transaction_id
    WHERE t.portfolio_id = $1 AND l.account_type = 'investment' AND l.asset_id IS NOT NULL
), holdings AS (
    SELECT account_id, asset_id, sum(quantity_delta) AS quantity,
           CASE WHEN coalesce(sum(quantity_delta) FILTER (WHERE reporting_currency <> 'USD'), 0) = 0
                THEN sum(reporting_amount) FILTER (WHERE reporting_currency = 'USD')
           END AS cost_basis, max(activity_date) AS last_activity
    FROM movements
    GROUP BY account_id, asset_id
    HAVING sum(quantity_delta) <> 0
), active AS (
    SELECT m.*, v.currency, v.amount, v.amount + v.fees AS cost,
           row_number() OVER (PARTITION BY m.account_id, m.asset_id
                              ORDER BY m.activity_date, m.created_at, m.id) AS seq
    FROM movements m
    LEFT JOIN transaction_values v ON v.transaction_id = m.id
    WHERE m.transaction_type <> 'reversal'
      AND NOT EXISTS (SELECT FROM financial_transactions r WHERE r.reverses_transaction_id = m.id)
), basis AS (
    SELECT account_id, asset_id, 0::bigint AS seq, 0::numeric AS units, 0::numeric AS vnd
    FROM holdings
    UNION ALL
    SELECT b.account_id, b.asset_id, a.seq, b.units + a.quantity_delta,
           CASE
             WHEN b.units + a.quantity_delta = 0 THEN 0
             WHEN a.transaction_type = 'opening_balance' AND a.currency = 'VND' THEN b.vnd + a.amount
             WHEN a.transaction_type = 'buy' AND a.currency = 'VND' THEN b.vnd + a.cost
             WHEN a.transaction_type = 'sell' AND b.units > 0 THEN
               round(b.vnd * (b.units + a.quantity_delta) / b.units, 12)
             WHEN a.transaction_type = 'split' THEN b.vnd
             -- Mixed currencies and transferred lots need separate provenance.
           END
    FROM basis b JOIN active a USING (account_id, asset_id)
    WHERE a.seq = b.seq + 1
), last_basis AS (
    SELECT DISTINCT ON (account_id, asset_id) * FROM basis
    ORDER BY account_id, asset_id, seq DESC
)
SELECT h.account_id, account.name AS account_name, h.asset_id, asset.symbol,
       h.quantity, h.cost_basis, CASE WHEN b.units = h.quantity THEN b.vnd END AS cost_basis_vnd,
       p.observed_on, p.source AS price_source, p.price, p.vnd_per_usd,
       round(h.quantity * p.price * CASE p.quote_currency
           WHEN 'VND' THEN 1 WHEN 'USD' THEN fx.price END, 0) AS market_vnd,
       round(h.quantity * p.price / CASE WHEN p.quote_currency = 'VND' THEN p.vnd_per_usd ELSE 1 END, 2) AS market_usd
FROM holdings h
JOIN last_basis b USING (account_id, asset_id)
JOIN accounts account ON account.id = h.account_id
JOIN assets asset ON asset.id = h.asset_id
LEFT JOIN market_instruments instrument ON instrument.pair = asset.market_pair
LEFT JOIN latest_quotes fx ON fx.pair = 'USD/VND' AND NOT fx.stale
LEFT JOIN LATERAL (
    SELECT observed_on, source, price, vnd_per_usd, quote_currency, recorded_at, true AS manual FROM manual_prices
    WHERE asset_id = h.asset_id AND quote_currency = asset.quote_currency
      AND observed_on BETWEEN h.last_activity AND CURRENT_DATE
    UNION ALL
    SELECT observed_on, CASE WHEN asset.instrument_id='OKX:USDT' THEN 'CoinGecko · Frankfurter'
                ELSE instrument.provider || ' ' || crypto_prices.pair || ' · CoinGecko · Frankfurter' END,
           CASE WHEN asset.quote_currency = 'USD' THEN usd ELSE vnd END,
           CASE WHEN asset.quote_currency = 'VND' THEN vnd_per_usd END,
           asset.quote_currency, observed_at, false
    FROM crypto_prices
    WHERE (asset.market_pair = crypto_prices.pair OR (asset.instrument_id='OKX:USDT' AND crypto_prices.pair='USDT/VND'))
      AND asset.quote_currency IN ('VND','USD')
      AND observed_on BETWEEN h.last_activity AND CURRENT_DATE
    UNION ALL
    SELECT (q.observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date,
           CASE q.provider WHEN 'FireAnt' THEN 'FireAnt close'
                ELSE 'FireAnt intraday · ' || to_char(q.observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh', 'HH24:MI') || ' ICT' END,
           q.price, fx.price, asset.quote_currency, q.observed_at, false
    FROM market_quotes q
    WHERE q.observed_at <= now()
      AND ((q.provider = 'FireAnt' AND q.observed_at >= now() - interval '5 days')
        OR (q.provider = 'FireAnt intraday' AND q.observed_at >= now() - interval '45 minutes'))
      AND q.pair = asset.market_pair
      AND asset.quote_currency = 'VND'
      AND (q.observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date >= h.last_activity
    ORDER BY observed_on DESC, manual DESC, recorded_at DESC LIMIT 1
) p ON true
ORDER BY account.name, asset.symbol
