# Contributing to Vestora

Keep changes small, readable, and consistent with the existing project. Financial correctness and clear ownership boundaries take priority over adding abstractions.

## Where code belongs

- `apps/api`: Axum routes, authentication, request validation, and application orchestration. Keep handlers focused on HTTP concerns and calls into the crates.
- `crates/domain`: financial types and rules. Keep this code independent of Axum and SQLx so it can be tested directly.
- `crates/persistence`: SQLx queries, migrations, transaction boundaries, and database-backed operations.
- `apps/web`: Next.js pages and UI. Use the existing authenticated `/api/backend/...` proxy for API requests; do not expose access tokens to browser code.
- `migrations`: ordered, forward-only PostgreSQL schema changes. Add a new timestamped migration instead of editing a migration that may already have been applied.

Put a rule at the narrowest layer that owns it. For example, HTTP shape belongs in the API, portfolio ownership checks belong at the application boundary, and cost-basis rules belong in the domain crate.

## Financial data rules

- Use `rust_decimal::Decimal` for quantities, prices, fees, rates, and money. Do not convert financial values to `f32` or `f64` for calculations.
- Send financial values to and from TypeScript as decimal strings. Do not use JavaScript `number` for financial arithmetic.
- Validate positive values, currency compatibility, and date ordering at the boundary where the operation is applied. Use checked Decimal arithmetic for calculations that can overflow.
- Round only where the posting rules specify it. Keep source amounts and provider observations with their provenance so calculations can be reviewed later.
- PostgreSQL is the durable source of truth. Holdings and balances come from posted transactions and ledger entries, not UI state or workbook summaries.
- Do not invent prices, FX rates, account mappings, fees, transaction dates, or provider coverage. Missing source data must remain visible for review.
- Make transaction writes idempotent. A repeated key with a different request must fail rather than silently changing a posted record.

## API and database conventions

- Keep endpoints portfolio-scoped and verify the authenticated user owns the portfolio before reading or writing its records.
- Validate external input and return the existing API error shape. Avoid returning SQL errors, tokens, or other secrets to clients.
- Keep a complete financial operation and its balanced journal in one database transaction.
- Preserve the source and audit trail for imports, manual changes, FX, and transaction reversals. Correct posted activity with an auditable reversal or adjustment.
- Use clear migration names in `YYYYMMDDNNNN_description.sql` form, matching existing files. Include database constraints for invariants that PostgreSQL can enforce.

## Tests and verification

Add tests alongside the behavior being changed:

- Domain arithmetic and invariants: unit tests in `crates/domain`.
- Database transactions, idempotency, ownership, and migrations: integration tests in `crates/persistence/tests` or API tests when the behavior crosses the HTTP boundary.
- Workbook parsing: test formulas, cached values, missing data, duplicates, and reconciliation using a small fixture. Keep private user workbooks out of the repository.
- Frontend changes: run the TypeScript typecheck and production build. Add focused UI tests when a frontend test runner is introduced.

Before submitting, run:

```sh
make format
make check
```

`make check` runs the Rust format check, strict Clippy, web TypeScript typecheck, workspace tests, and production web build. `make format` currently formats Rust code with rustfmt; the web app does not yet have a configured formatter.

## Local configuration

Keep credentials in `.env` or local secret storage. Never commit Auth0 secrets, access tokens, private workbooks, or exported Postman environments containing secrets. Use synthetic data for examples and label it clearly.
