-- Public reference data is shared. Manual overrides remain scoped to an asset.
CREATE TABLE market_quotes (
    pair text NOT NULL,
    provider text NOT NULL,
    observed_at timestamptz NOT NULL,
    price numeric NOT NULL CHECK (price > 0),
    received_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (pair, observed_at, price)
);

CREATE TABLE market_fetches (
    pair text PRIMARY KEY,
    attempted_at timestamptz NOT NULL,
    status text NOT NULL
);

CREATE VIEW latest_quotes AS
SELECT DISTINCT ON (pair) *,
       observed_at < now() - CASE pair
           WHEN 'USD/VND' THEN interval '5 days'
           WHEN 'USDT/VND' THEN interval '90 minutes'
           ELSE interval '45 minutes'
       END AS stale
FROM market_quotes
WHERE observed_at <= now()
ORDER BY pair, observed_at DESC, received_at DESC;

CREATE VIEW crypto_prices AS
SELECT left(c.pair, 3) AS symbol,
       (c.observed_at AT TIME ZONE 'UTC')::date AS observed_on,
       c.observed_at,
       round(c.price * tether.price, 12) AS vnd,
       round(c.price * tether.price / fx.price, 12) AS usd,
       fx.price AS vnd_per_usd
FROM latest_quotes c
JOIN latest_quotes tether ON tether.pair = 'USDT/VND'
JOIN latest_quotes fx ON fx.pair = 'USD/VND'
WHERE c.pair IN ('BTC/USDT','BNB/USDT')
  AND NOT (c.stale OR tether.stale OR fx.stale);
