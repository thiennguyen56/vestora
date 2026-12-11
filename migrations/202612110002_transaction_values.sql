CREATE TABLE transaction_values (
    transaction_id UUID PRIMARY KEY REFERENCES financial_transactions(id),
    quantity NUMERIC CHECK (quantity IS NULL OR quantity > 0),
    unit_price NUMERIC CHECK (unit_price IS NULL OR unit_price > 0),
    fees NUMERIC CHECK (fees IS NULL OR fees >= 0),
    amount NUMERIC CHECK (amount IS NULL OR amount > 0),
    destination_amount NUMERIC CHECK (destination_amount IS NULL OR destination_amount > 0),
    split_factor NUMERIC CHECK (split_factor IS NULL OR split_factor > 0),
    currency CHAR(3) CHECK (currency IS NULL OR currency = upper(currency)),
    destination_currency CHAR(3) CHECK (
        destination_currency IS NULL OR destination_currency = upper(destination_currency)
    )
);
