CREATE TABLE import_batches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    portfolio_id UUID NOT NULL REFERENCES portfolios(id),
    filename TEXT NOT NULL,
    source_sha256 BYTEA NOT NULL,
    status TEXT NOT NULL DEFAULT 'staged' CHECK (status IN ('staged', 'committed')),
    sheet_count SMALLINT NOT NULL,
    formula_count INTEGER NOT NULL,
    transaction_count INTEGER NOT NULL,
    review_decisions JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (portfolio_id, source_sha256)
);

CREATE TABLE import_rows (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_id UUID NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
    sheet_name TEXT NOT NULL,
    source_row INTEGER NOT NULL,
    row_kind TEXT NOT NULL CHECK (row_kind IN ('trade', 'workbook_data')),
    raw_values JSONB NOT NULL,
    formulas JSONB NOT NULL,
    cached_values JSONB NOT NULL,
    source_asset TEXT,
    activity_date DATE,
    source_currency CHAR(3),
    quantity NUMERIC,
    unit_price NUMERIC,
    amount NUMERIC,
    fees NUMERIC,
    account_id UUID REFERENCES accounts(id),
    asset_id UUID REFERENCES assets(id),
    fx_rate NUMERIC CHECK (fx_rate IS NULL OR fx_rate > 0),
    fx_source TEXT,
    fx_observed_at DATE,
    decision TEXT,
    transaction_id UUID REFERENCES financial_transactions(id),
    warnings JSONB NOT NULL DEFAULT '[]'::jsonb,
    UNIQUE (batch_id, sheet_name, source_row)
);

CREATE INDEX import_rows_batch_idx ON import_rows(batch_id, sheet_name, source_row);

CREATE TABLE import_audit_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_id UUID NOT NULL REFERENCES import_batches(id),
    actor_user_id UUID NOT NULL REFERENCES users(id),
    action TEXT NOT NULL CHECK (action IN ('mapping_updated', 'fx_updated', 'review_updated', 'committed')),
    payload JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX import_audit_events_batch_idx ON import_audit_events(batch_id, created_at);
