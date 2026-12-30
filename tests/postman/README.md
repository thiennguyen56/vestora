# Vestora Postman API tests

This folder contains a Postman collection and a local environment for the Rust backend.

## Import and configure

1. In Postman, import `Vestora Backend API.postman_collection.json` and `Vestora Local.postman_environment.json`.
2. Select the **Vestora Local** environment.
3. Set `auth0Domain` (hostname only), `auth0ClientId`, `auth0ClientSecret`, and `auth0Audience` in the environment. In Auth0, make sure the Regular Web Application is allowed to request the Vestora API. To sign in as your user from Postman, open the collection's **Authorization** tab, change the type to **OAuth 2.0**, and configure Authorization Code with `https://{{auth0Domain}}/authorize`, `https://{{auth0Domain}}/oauth/token`, client ID `{{auth0ClientId}}`, client secret `{{auth0ClientSecret}}`, and scope `openid profile email`. Set the Auth Request Param `audience` to `{{auth0Audience}}` and use callback URL `https://oauth.pstmn.io/v1/callback`. Add that callback URL to the Auth0 application's Allowed Callback URLs, click **Get New Access Token**, sign in, then click **Use Token**. Postman applies the collection token to protected requests. Do not use an ID token; the API requires an access token. Postman documents Authorization Code and custom auth request parameters [here](https://learning.postman.com/docs/use/send-requests/authorization/oauth-20).
4. Alternatively, paste an Auth0 API access token into the environment's secret `accessToken` variable. Do not commit the token or share an exported environment containing it.
5. Ensure the local services are running with `docker compose up --build -d`.

## Temporarily read the token from the local web app

If you have already signed in through the Vestora UI, you can ask the Next.js
server to print the API access token it holds:

1. Set `AUTH0_LOG_ACCESS_TOKEN=true` in your local `.env` file.
2. Restart the web service with `docker compose up --build -d web`.
3. Sign in at `http://localhost:3000`, then open `http://localhost:3000/api/backend/me` once. That request retrieves the token and forwards the request to the Rust API.
4. Copy the `access_token` value from `docker compose logs --since=2m web` into the Postman environment's secret `accessToken` variable.
5. Set `AUTH0_LOG_ACCESS_TOKEN=false` and restart the web service again.

Logging is disabled by default and emits only the first token per web-server
process. It is guarded by a local Compose marker and the explicit environment
flag. Keep the flag off outside local development and do not share logs or
environment exports containing the token.

## Run the workflow

Run the collection in the Postman Collection Runner, in its listed order. The first request checks `/healthz`, creates a fresh `runId`, and sets today's `activityDate`. The remaining requests create a portfolio, two accounts, an asset, and sample financial activity, then exercise all read endpoints.

Every transaction request uses a run-specific idempotency key. All the sample activity occurs on the same date so the account/asset posting order remains valid. The deposit and split reversals are deliberately placed immediately after their source activities because reversals are allowed only while no later activity has affected those ledger lines.

The final Authorization request intentionally has no token and should return `401` when Auth0 is configured. It will return `503` if the API itself has no Auth0 settings.

## API coverage

- Public: `GET /healthz`, `GET /readyz`
- Identity: `GET /api/me`
- Portfolios: `GET/POST /api/portfolios`, `GET /api/portfolios/{portfolio_id}`
- Accounts: `GET/POST /api/portfolios/{portfolio_id}/accounts`
- Assets: `GET/POST /api/portfolios/{portfolio_id}/assets`
- Transactions: `POST /api/portfolios/{portfolio_id}/transactions` with `trade`, `cash_movement`, `cash_transfer`, `currency_transfer`, `asset_transfer`, `split`, and `reversal` examples
- Portfolio views: `GET /api/portfolios/{portfolio_id}/positions`, `GET /api/portfolios/{portfolio_id}/cash-balances`
- Workbook import: see [`docs/workbook-import.md`](../../docs/workbook-import.md) for the staged upload, preview, mapping, FX, review, and commit workflow. Upload the workbook as a binary body with Postman; do not put the private workbook in the collection or repository.

The examples use fabricated quantities, prices, fees, and FX rates for exercising API behavior. The cross-currency rate is explicitly synthetic and is not market data. Do not use these examples for financial records or valuation.

When requests fail, check the response body, API logs (`docker compose logs -f api`), and the response's `x-request-id`.
