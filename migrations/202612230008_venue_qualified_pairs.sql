-- Some local tickers are also currency codes (for example the Vietnamese stock USD).
ALTER TABLE market_instruments DROP CONSTRAINT market_instruments_pair_check;
ALTER TABLE market_instruments ADD CHECK (pair ~ '^(VN:)?[A-Z0-9]{1,24}/(VND|USDT|USDC)$');
DELETE FROM instrument_sync WHERE source='Vietnam';
