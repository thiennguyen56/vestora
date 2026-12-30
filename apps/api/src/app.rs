use std::time::Duration;

use axum::{
    Router,
    body::Body,
    extract::{MatchedPath, State},
    http::{HeaderValue, Request, StatusCode, header::HeaderName},
    middleware,
    response::Response,
    routing::get,
};
use tower_http::trace::TraceLayer;
use tracing::{Span, info_span};
use uuid::Uuid;

use crate::{
    auth::{ApiState, require_user},
    routes,
};

pub fn router(state: ApiState) -> Router {
    let protected_api = Router::new()
        .route("/me", get(routes::portfolios::current_user))
        .route(
            "/portfolios",
            get(routes::portfolios::list_portfolios).post(routes::portfolios::create_portfolio),
        )
        .route(
            "/portfolios/{portfolio_id}",
            get(routes::portfolios::get_portfolio),
        )
        .nest("/portfolios/{portfolio_id}", routes::finance::router())
        .nest(
            "/portfolios/{portfolio_id}/imports",
            routes::imports::router(),
        )
        .route_layer(middleware::from_fn_with_state(state.clone(), require_user));

    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(readiness))
        .nest("/api", protected_api)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request<Body>| {
                    let request_id = request
                        .extensions()
                        .get::<RequestTraceId>()
                        .map(|id| id.0.as_str())
                        .unwrap_or("missing");
                    let route = request
                        .extensions()
                        .get::<MatchedPath>()
                        .map(MatchedPath::as_str)
                        .unwrap_or("unmatched");
                    info_span!(
                        "http.request",
                        request_id,
                        method = %request.method(),
                        route,
                    )
                })
                .on_response(|response: &Response, latency: Duration, span: &Span| {
                    let status = response.status();
                    if status.is_server_error() {
                        tracing::error!(
                            parent: span,
                            %status,
                            latency_ms = latency.as_millis() as u64,
                            "request completed"
                        );
                    } else if latency >= Duration::from_secs(1) {
                        tracing::warn!(
                            parent: span,
                            %status,
                            latency_ms = latency.as_millis() as u64,
                            "request completed"
                        );
                    } else {
                        tracing::info!(
                            parent: span,
                            %status,
                            latency_ms = latency.as_millis() as u64,
                            "request completed"
                        );
                    }
                }),
        )
        .layer(middleware::from_fn(assign_request_id))
        .with_state(state)
}

#[derive(Clone)]
struct RequestTraceId(String);

async fn assign_request_id(mut request: Request<Body>, next: middleware::Next) -> Response {
    let request_id = Uuid::new_v4().to_string();
    request
        .extensions_mut()
        .insert(RequestTraceId(request_id.clone()));

    let mut response = next.run(request).await;
    response.headers_mut().insert(
        HeaderName::from_static("x-request-id"),
        HeaderValue::from_str(&request_id).expect("UUID is a valid header value"),
    );
    response
}

async fn readiness(State(state): State<ApiState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, "ready"),
        Err(error) => {
            tracing::error!(%error, "database readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}
