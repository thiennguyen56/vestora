CREATE TABLE market_instruments (
    pair text PRIMARY KEY,
    provider text NOT NULL CHECK (provider IN ('Binance','OKX','FireAnt')),
    category text NOT NULL CHECK (category IN ('Crypto','Vietnamese equity','Vietnamese ETF','Tokenized stock or ETF')),
    auto_asset_type text,
    CHECK (pair ~ '^[A-Z0-9]{1,24}/(VND|USDT)$'),
    CHECK ((provider = 'FireAnt') = (split_part(pair,'/',2) = 'VND')),
    CHECK (pair NOT IN ('USD/VND','USDT/VND'))
);
CREATE UNIQUE INDEX market_instruments_default_symbol ON market_instruments (split_part(pair,'/',1), auto_asset_type) WHERE auto_asset_type IS NOT NULL;
INSERT INTO market_instruments VALUES
('BTC/USDT','Binance','Crypto','crypto'),
('BNB/USDT','Binance','Crypto','crypto'),
('XSPY/USDT','OKX','Tokenized stock or ETF',NULL),
('E1VFVN30/VND','FireAnt','Vietnamese ETF','fund'),
('FUEVFVND/VND','FireAnt','Vietnamese ETF','fund');

ALTER TABLE assets ADD COLUMN market_pair text REFERENCES market_instruments(pair);
CREATE FUNCTION default_market_pair() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    SELECT pair INTO NEW.market_pair FROM market_instruments
    WHERE split_part(pair,'/',1) = NEW.symbol AND auto_asset_type = NEW.asset_type
      AND (provider <> 'FireAnt' OR NEW.quote_currency = 'VND')
      AND NEW.quote_currency IN ('USD','VND');
    RETURN NEW;
END $$;
CREATE TRIGGER assets_default_market_pair BEFORE INSERT ON assets
FOR EACH ROW WHEN (NEW.market_pair IS NULL) EXECUTE FUNCTION default_market_pair();
UPDATE assets a SET market_pair = i.pair FROM market_instruments i
WHERE (a.okx_instrument = 'XSPY-USDT' AND i.pair = 'XSPY/USDT')
   OR (a.symbol = split_part(i.pair,'/',1) AND a.asset_type = i.auto_asset_type
       AND (i.provider <> 'FireAnt' OR a.quote_currency = 'VND') AND a.quote_currency IN ('USD','VND'));
ALTER TABLE assets DROP COLUMN okx_instrument;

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
JOIN market_instruments i ON i.pair = c.pair AND i.provider = c.provider
WHERE i.provider IN ('Binance','OKX') AND NOT (c.stale OR tether.stale OR fx.stale);
