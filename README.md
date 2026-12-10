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
readiness. OIDC login and portfolio features are not implemented in this
foundation milestone.
