-- A workbook SPY symbol alone is insufficient to identify a tokenized holding.
ALTER TABLE assets ADD COLUMN okx_instrument text
    CHECK (okx_instrument IS NULL OR (okx_instrument = 'XSPY-USDT' AND symbol IN ('SPY', 'XSPY') AND quote_currency = 'USD'));

CREATE OR REPLACE VIEW crypto_prices AS
SELECT split_part(c.pair, '/', 1) AS symbol,
       (c.observed_at AT TIME ZONE 'UTC')::date AS observed_on,
       c.observed_at,
       round(c.price * tether.price, 12) AS vnd,
       round(c.price * tether.price / fx.price, 12) AS usd,
       fx.price AS vnd_per_usd
FROM latest_quotes c
JOIN latest_quotes tether ON tether.pair = 'USDT/VND'
JOIN latest_quotes fx ON fx.pair = 'USD/VND'
WHERE (c.pair IN ('BTC/USDT','BNB/USDT') OR (c.pair = 'XSPY/USDT' AND c.provider = 'OKX'))
  AND NOT (c.stale OR tether.stale OR fx.stale);
