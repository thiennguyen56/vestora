# Observability

The API emits newline-delimited JSON logs to stdout. Docker collects those logs,
so local development and container deployments use the same output format.

Each HTTP request gets a server-generated `x-request-id` response header and a
request span. The completion event records the request ID, HTTP method, matched
route template, status, and latency. Server errors are logged at `ERROR`, slow
requests (one second or longer) at `WARN`, and other completions at `INFO`.

The request span intentionally excludes query strings, headers, and request or
response bodies. In particular, never log access tokens, cookies, credentials,
or financial payloads. Add operation-level spans around slow or important
workflows using stable identifiers and durations, rather than dumping records.

## Local use

```sh
docker compose logs -f api
```

Change verbosity through `RUST_LOG` in `.env`, then restart the API. For example,
`RUST_LOG=debug,sqlx=warn` enables application debug events while keeping SQLx
noise low. Avoid enabling SQL statement or bind-value logging with real account
data.

The API keeps `/healthz` as a process liveness check and `/readyz` as a database
readiness check. These endpoints do not need authentication. A failed readiness
check returns `503`; it is also recorded as a structured error event.

## Current boundary

This milestone provides structured logs and request-level tracing in the API
process. It does not yet export distributed traces to an OpenTelemetry collector
or expose application metrics. When deploying beyond local development, send
stdout to the platform's managed log service. Add OTLP trace export and metrics
when there is a collector and dashboard to receive them; keep the request ID as
the correlation key across the web app and API.
