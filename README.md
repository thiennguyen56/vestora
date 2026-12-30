# Vestora

Personal wealth management platform.

See [Contributing](CONTRIBUTING.md) for code boundaries, financial data rules, and local checks.

## Local development

The first milestone provides a Next.js web shell, a Rust API, and PostgreSQL.
For day-to-day UI development, start the services with the development override:

```sh
docker compose -f compose.yaml -f compose.dev.yaml up --build
```

The web app is available at http://localhost:3000, the API at
http://localhost:8080, and PostgreSQL at localhost:5432. The API applies SQLx
migrations at startup. Web source files are bind-mounted and Next.js hot reloads
UI changes without rebuilding the image. Dependencies and the Next.js build
cache live in Docker volumes. Copy `.env.example` to `.env` to override local
settings.

If `package.json` or `package-lock.json` changes, refresh the dependency volume
with:

```sh
docker compose -f compose.yaml -f compose.dev.yaml exec web npm ci
```

Rust API source changes still require rebuilding the API image. To run the
production-style web image without a source mount, use `docker compose up --build`.

The API exposes `/healthz` for process health and `/readyz` for database
readiness. Protected routes require an Auth0 access token; the Next.js server
handles login and forwards tokens to the API without exposing them to browser
code.

The API writes structured JSON request logs to stdout. Each response includes
an `x-request-id`; use it to find the matching request log. For local logs, run
`docker compose logs -f api`. See [Observability](docs/observability.md) for
the logged fields, verbosity settings, and data-safety guidance.

Importable Postman requests for the backend are in [tests/postman](tests/postman/README.md).
The authenticated workbook setup and review UI is available at `/imports`; see the [workbook import guide](docs/workbook-import.md) for its account, asset, FX, and commit workflow.

### Configure Auth0

1. Create a **Regular Web Application** in Auth0 and an API. Set the API signing
   algorithm to RS256 and copy its Identifier as `AUTH0_API_AUDIENCE`.
2. Add `http://localhost:3000/auth/callback` to Allowed Callback URLs and
   `http://localhost:3000` to Allowed Logout URLs and Web Origins.
3. Copy `.env.example` to `.env`. Set `AUTH0_DOMAIN` (host only), client ID,
   client secret, and the exact API Identifier. Generate `AUTH0_SECRET` with
   `openssl rand -hex 32`.
4. Start the development stack with `docker compose -f compose.yaml -f compose.dev.yaml up --build` and open
   http://localhost:3000. Without complete Auth0 settings, the overview shows
   a setup state and protected API routes return `503`; no sample portfolio
   balances are presented as real data.

The browser can call the authenticated API through `/api/backend/...`; for
example, `/api/backend/me` maps to the Rust API's `/api/me` endpoint. The API
also provides owner-scoped portfolio list, create, and detail routes under
`/api/portfolios`.

For personal workspace organization, each user can create up to 10 portfolios,
and each portfolio can contain up to 50 accounts. The API enforces both limits
atomically and returns a conflict response when a limit is reached.

### Financial activity API

The first financial-engine API is scoped under a portfolio:

- `POST` and `GET /api/backend/portfolios/{portfolio_id}/accounts`
- `POST` and `GET /api/backend/portfolios/{portfolio_id}/assets`
- `POST /api/backend/portfolios/{portfolio_id}/transactions`
- `GET /api/backend/portfolios/{portfolio_id}/positions`
- `GET /api/backend/portfolios/{portfolio_id}/cash-balances`

For example, after creating a portfolio, create an account and asset with JSON
requests. Amounts, prices, quantities, FX rates, position quantities, and cost
basis are decimal strings. Trade activity includes an idempotency key, date,
and FX provenance:

```json
{
  "idempotency_key": "broker-trade-2026-12-11-001",
  "activity_date": "2026-12-11",
  "activity": {
    "type": "trade",
    "side": "buy",
    "account_id": "ACCOUNT_UUID",
    "asset_id": "ASSET_UUID",
    "quantity": "10.5",
    "unit_price": "25.00",
    "fees": "1.00",
    "currency": "USD",
    "fx": {
      "rate": "1",
      "source": "same_currency",
      "observed_at": "2026-12-11"
    }
  }
}
```

Supported activity types are `trade` (`buy` or `sell`), `cash_movement`
(`deposit` or `withdrawal`), `cash_transfer`, `currency_transfer`,
`asset_transfer`, `split`, and `reversal`. Retrying the same idempotency key
with the same request returns the original transaction; using it with a
different request returns `409 Conflict`. Transactions are posted in
nondecreasing date order for each account and asset so cost basis remains
reproducible. A reversal is allowed only when no later ledger activity affects
the journal lines being reversed.
