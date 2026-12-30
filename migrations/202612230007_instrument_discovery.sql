ALTER TABLE market_instruments ADD COLUMN listed boolean NOT NULL DEFAULT true;
CREATE TABLE onboarding_instruments (
    instrument_id text PRIMARY KEY,
    symbol text NOT NULL,
    venue text NOT NULL,
    asset_type text NOT NULL,
    category text NOT NULL,
    valuation_currency text NOT NULL,
    market_pair text REFERENCES market_instruments(pair),
    listed boolean NOT NULL DEFAULT true
);
INSERT INTO onboarding_instruments SELECT provider || ':' || pair, split_part(pair,'/',1),provider,
    coalesce(auto_asset_type,'other'),category,CASE WHEN provider='FireAnt' THEN 'VND' ELSE 'USD' END,pair,true
FROM market_instruments WHERE provider <> 'Binance';
INSERT INTO onboarding_instruments VALUES
('VCBF:VCBFFIF','VCBFFIF','VCBF','fund','Vietnamese fund','VND',NULL,true),
('TCBS:TCBF','TCBF','TCBS','fund','Vietnamese fund','VND',NULL,true);
CREATE TABLE instrument_sync (source text PRIMARY KEY, attempted_at timestamptz NOT NULL);
ALTER TABLE assets ADD COLUMN instrument_id text REFERENCES onboarding_instruments(instrument_id);
UPDATE onboarding_instruments SET instrument_id='OKX:XSPY' WHERE instrument_id='OKX:XSPY/USDT';
UPDATE assets a SET instrument_id=i.instrument_id FROM onboarding_instruments i WHERE a.market_pair=i.market_pair;
CREATE UNIQUE INDEX assets_portfolio_instrument ON assets(portfolio_id,instrument_id);

ALTER TABLE market_instruments DROP CONSTRAINT market_instruments_pair_check;
ALTER TABLE market_instruments ADD CHECK (pair ~ '^[A-Z0-9]{1,24}/(VND|USDT|USDC)$');
CREATE OR REPLACE VIEW crypto_prices AS
WITH rates AS (
    SELECT c.pair,c.observed_at,
           c.price * CASE split_part(c.pair,'/',2) WHEN 'USDT' THEN 1 ELSE bridge.price END AS usdt
    FROM latest_quotes c
    JOIN market_instruments i ON i.pair=c.pair AND i.provider=c.provider AND i.listed
    LEFT JOIN latest_quotes bridge ON bridge.pair='USDC/USDT' AND bridge.provider='OKX' AND NOT bridge.stale
    WHERE i.provider IN ('Binance','OKX') AND NOT c.stale
      AND (split_part(c.pair,'/',2)='USDT' OR bridge.price IS NOT NULL)
    UNION ALL
    SELECT 'USDT/VND',observed_at,1 FROM latest_quotes WHERE pair='USDT/VND' AND NOT stale
)
SELECT split_part(r.pair,'/',1) AS symbol,(r.observed_at AT TIME ZONE 'UTC')::date AS observed_on,
       r.observed_at,round(r.usdt*t.price,12) AS vnd,round(r.usdt*t.price/f.price,12) AS usd,
       f.price AS vnd_per_usd,r.pair
FROM rates r
JOIN latest_quotes t ON t.pair='USDT/VND' AND NOT t.stale
JOIN latest_quotes f ON f.pair='USD/VND' AND NOT f.stale;

INSERT INTO onboarding_instruments VALUES
('OKX:BTC','BTC','OKX','crypto','Crypto','USD','BTC/USDT',true),
('OKX:BNB','BNB','OKX','crypto','Crypto','USD','BNB/USDT',true);
UPDATE assets a SET instrument_id=i.instrument_id FROM onboarding_instruments i
WHERE a.instrument_id IS NULL AND i.symbol=a.symbol AND (i.market_pair=a.market_pair OR
(i.market_pair IS NULL AND a.quote_currency='VND' AND i.asset_type=a.asset_type));
ALTER TABLE onboarding_instruments ADD COLUMN display_name text;
ALTER TABLE market_instruments ADD COLUMN exchange text;
UPDATE market_instruments SET exchange='HOSTC' WHERE provider='FireAnt';
ALTER TABLE assets DROP CONSTRAINT assets_portfolio_id_symbol_key;
CREATE UNIQUE INDEX assets_legacy_symbol ON assets(portfolio_id,symbol) WHERE instrument_id IS NULL;
