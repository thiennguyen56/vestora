ALTER TABLE financial_transactions DROP CONSTRAINT financial_transactions_transaction_type_check,
    ADD CONSTRAINT financial_transactions_transaction_type_check CHECK (transaction_type IN (
        'buy', 'sell', 'deposit', 'withdrawal', 'cash_transfer', 'currency_transfer',
        'asset_transfer', 'split', 'reversal', 'opening_balance'
    ));
