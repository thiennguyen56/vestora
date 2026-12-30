-- A retry or concurrent worker must not create another close for the same session.
CREATE UNIQUE INDEX fireant_daily_close
ON market_quotes (pair, ((observed_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date))
WHERE provider = 'FireAnt';

CREATE OR REPLACE VIEW latest_quotes AS
SELECT DISTINCT ON (pair) *,
       observed_at < now() - CASE
           WHEN provider = 'FireAnt' THEN interval '5 days'
           WHEN pair = 'USD/VND' THEN interval '5 days'
           WHEN pair = 'USDT/VND' THEN interval '90 minutes'
           ELSE interval '45 minutes'
       END AS stale
FROM market_quotes
WHERE observed_at <= now()
ORDER BY pair, observed_at DESC, received_at DESC;
