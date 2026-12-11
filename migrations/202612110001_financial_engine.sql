CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    portfolio_id UUID NOT NULL REFERENCES portfolios(id),
    name TEXT NOT NULL,
    account_type TEXT NOT NULL CHECK (account_type IN ('brokerage', 'retirement', 'bank', 'cash', 'other')),
    default_currency CHAR(3) NOT NULL CHECK (default_currency = upper(default_currency)),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, portfolio_id),
    UNIQUE (portfolio_id, name)
);

CREATE INDEX accounts_portfolio_id_idx ON accounts(portfolio_id);

CREATE TABLE assets (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    portfolio_id UUID NOT NULL REFERENCES portfolios(id),
    symbol TEXT NOT NULL,
    name TEXT NOT NULL,
    asset_type TEXT NOT NULL CHECK (asset_type IN ('equity', 'fund', 'bond', 'crypto', 'commodity', 'other')),
    quote_currency CHAR(3) NOT NULL CHECK (quote_currency = upper(quote_currency)),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, portfolio_id),
    UNIQUE (portfolio_id, symbol)
);

CREATE INDEX assets_portfolio_id_idx ON assets(portfolio_id);

CREATE TABLE financial_transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    portfolio_id UUID NOT NULL REFERENCES portfolios(id),
    account_id UUID NOT NULL,
    transaction_type TEXT NOT NULL CHECK (
        transaction_type IN (
            'buy', 'sell', 'deposit', 'withdrawal', 'cash_transfer',
            'currency_transfer', 'asset_transfer', 'split', 'reversal'
        )
    ),
    activity_date DATE NOT NULL,
    idempotency_key TEXT NOT NULL CHECK (length(trim(idempotency_key)) BETWEEN 1 AND 200),
    request_hash BYTEA NOT NULL,
    request_data JSONB NOT NULL,
    asset_id UUID,
    reverses_transaction_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (account_id, portfolio_id) REFERENCES accounts(id, portfolio_id),
    FOREIGN KEY (asset_id, portfolio_id) REFERENCES assets(id, portfolio_id),
    FOREIGN KEY (reverses_transaction_id) REFERENCES financial_transactions(id),
    UNIQUE (portfolio_id, idempotency_key),
    UNIQUE (reverses_transaction_id)
);

CREATE INDEX financial_transactions_portfolio_date_idx
    ON financial_transactions(portfolio_id, activity_date, created_at);

CREATE TABLE ledger_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id UUID NOT NULL UNIQUE REFERENCES financial_transactions(id),
    reporting_currency CHAR(3) NOT NULL CHECK (reporting_currency = upper(reporting_currency)),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE ledger_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ledger_entry_id UUID NOT NULL REFERENCES ledger_entries(id),
    line_number SMALLINT NOT NULL,
    account_type TEXT NOT NULL CHECK (
        account_type IN ('cash', 'investment', 'capital', 'realized_profit_and_loss')
    ),
    account_id UUID NOT NULL REFERENCES accounts(id),
    asset_id UUID REFERENCES assets(id),
    currency CHAR(3) NOT NULL CHECK (currency = upper(currency)),
    amount NUMERIC NOT NULL,
    reporting_amount NUMERIC NOT NULL,
    quantity_delta NUMERIC NOT NULL DEFAULT 0,
    UNIQUE (ledger_entry_id, line_number)
);

CREATE TABLE transaction_fx (
    transaction_id UUID NOT NULL REFERENCES financial_transactions(id),
    line_number SMALLINT NOT NULL,
    source_currency CHAR(3) NOT NULL CHECK (source_currency = upper(source_currency)),
    reporting_currency CHAR(3) NOT NULL CHECK (reporting_currency = upper(reporting_currency)),
    rate NUMERIC NOT NULL CHECK (rate > 0),
    source TEXT NOT NULL CHECK (length(trim(source)) > 0),
    observed_at DATE NOT NULL,
    PRIMARY KEY (transaction_id, line_number)
);

CREATE INDEX ledger_lines_account_currency_idx
    ON ledger_lines(account_id, account_type, currency);

CREATE INDEX ledger_lines_asset_position_idx
    ON ledger_lines(account_id, asset_id)
    WHERE account_type = 'investment';
