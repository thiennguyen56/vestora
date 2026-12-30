CREATE TABLE manual_prices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    asset_id UUID NOT NULL REFERENCES assets(id),
    observed_on DATE NOT NULL,
    price NUMERIC NOT NULL CHECK (price > 0),
    quote_currency CHAR(3) NOT NULL,
    vnd_per_usd NUMERIC CHECK (vnd_per_usd > 0),
    source TEXT NOT NULL CHECK (length(trim(source)) BETWEEN 1 AND 200),
    actor_id UUID NOT NULL REFERENCES users(id),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX manual_prices_latest ON manual_prices(asset_id, observed_on DESC, recorded_at DESC);
