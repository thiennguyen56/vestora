# Vestora

Personal wealth management platform.

## Local development

The first milestone provides a Next.js web shell, a Rust API, and PostgreSQL.
Start the services with Docker Compose:

```sh
docker compose up --build
```

The web app is available at http://localhost:3000, the API at
http://localhost:8080, and PostgreSQL at localhost:5432. The API applies SQLx
migrations at startup. Copy `.env.example` to `.env` to override local settings.

The API exposes `/healthz` for process health and `/readyz` for database
readiness. Protected routes require an Auth0 access token; the Next.js server
handles login and forwards tokens to the API without exposing them to browser
code.

### Configure Auth0

1. Create a **Regular Web Application** in Auth0 and an API. Set the API signing
   algorithm to RS256 and copy its Identifier as `AUTH0_API_AUDIENCE`.
2. Add `http://localhost:3000/auth/callback` to Allowed Callback URLs and
   `http://localhost:3000` to Allowed Logout URLs and Web Origins.
3. Copy `.env.example` to `.env`. Set `AUTH0_DOMAIN` (host only), client ID,
   client secret, and the exact API Identifier. Generate `AUTH0_SECRET` with
   `openssl rand -hex 32`.
4. Restart the stack with `docker compose up --build` and open
   http://localhost:3000. Without complete Auth0 settings, the sample dashboard
   remains available and protected API routes return `503`.

The browser can call the authenticated API through `/api/backend/...`; for
example, `/api/backend/me` maps to the Rust API's `/api/me` endpoint. The API
also provides owner-scoped portfolio list, create, and detail routes under
`/api/portfolios`.
