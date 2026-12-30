use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    body::Body,
    extract::State,
    http::{Request, StatusCode, header::AUTHORIZATION},
    middleware::Next,
    response::{IntoResponse, Response},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

#[derive(Clone)]
pub struct ApiState {
    pub pool: PgPool,
    pub authenticator: Option<Auth0Authenticator>,
}

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: Uuid,
}

#[derive(Debug, Clone)]
pub struct Auth0Authenticator(Arc<Auth0Inner>);

#[derive(Debug)]
struct Auth0Inner {
    issuer: String,
    audience: String,
    jwks_uri: String,
    client: Client,
    keys: RwLock<JwkSet>,
    last_refresh: Mutex<Option<std::time::Instant>>,
}

#[derive(Debug, Deserialize)]
struct DiscoveryDocument {
    issuer: String,
    jwks_uri: String,
}

#[derive(Debug, Deserialize)]
struct AccessTokenClaims {
    sub: String,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: &'static str,
}

impl ApiError {
    fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            message: "unauthorized",
        }
    }

    fn auth_unavailable() -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: "authentication is not configured",
        }
    }

    pub fn bad_request() -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: "invalid request",
        }
    }

    pub fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "request failed",
        }
    }

    pub fn not_found() -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: "not found",
        }
    }

    pub fn conflict() -> Self {
        Self {
            status: StatusCode::CONFLICT,
            message: "request conflicts with existing financial activity",
        }
    }

    pub fn portfolio_limit_reached() -> Self {
        Self {
            status: StatusCode::CONFLICT,
            message: "portfolio limit reached (10 per user)",
        }
    }

    pub fn account_limit_reached() -> Self {
        Self {
            status: StatusCode::CONFLICT,
            message: "account limit reached (50 per portfolio)",
        }
    }

    pub fn from_database(error: sqlx::Error) -> Self {
        match &error {
            sqlx::Error::RowNotFound => Self::not_found(),
            sqlx::Error::Database(database_error)
                if database_error.code().as_deref() == Some("23505") =>
            {
                Self::conflict()
            }
            sqlx::Error::Database(database_error)
                if database_error.code().as_deref() == Some("23503") =>
            {
                Self::not_found()
            }
            _ => {
                tracing::error!(%error, "database request failed");
                Self::internal()
            }
        }
    }

    pub fn from_finance(error: vestora_persistence::FinanceError) -> Self {
        use vestora_persistence::FinanceError;

        match error {
            FinanceError::Database(error) => Self::from_database(error),
            FinanceError::MissingReportingBasis => Self {
                status: StatusCode::CONFLICT,
                message: "Set the opening balance’s historical reporting cost before changing this position.",
            },
            FinanceError::InvalidReference => Self::not_found(),
            FinanceError::IdempotencyConflict
            | FinanceError::ActivityOutOfOrder
            | FinanceError::ReversalUnavailable => Self::conflict(),
            FinanceError::InvalidJournal => Self::bad_request(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorBody {
                error: self.message,
            }),
        )
            .into_response()
    }
}

impl Auth0Authenticator {
    pub async fn connect(domain: &str, audience: &str) -> Result<Self, String> {
        let domain = domain.trim().trim_end_matches('/');
        if domain.is_empty() || domain.contains('/') || domain.contains("://") {
            return Err("AUTH0_DOMAIN must be a host name without a scheme or path".to_owned());
        }
        if audience.trim().is_empty() {
            return Err("AUTH0_API_AUDIENCE must not be empty".to_owned());
        }

        let issuer = format!("https://{domain}/");
        let client = Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "could not create Auth0 HTTP client".to_owned())?;
        let discovery_url = format!("https://{domain}/.well-known/openid-configuration");
        let discovery: DiscoveryDocument = client
            .get(discovery_url)
            .send()
            .await
            .map_err(|_| "could not reach Auth0 discovery endpoint".to_owned())?
            .error_for_status()
            .map_err(|_| "Auth0 discovery endpoint returned an error".to_owned())?
            .json()
            .await
            .map_err(|_| "Auth0 returned invalid discovery metadata".to_owned())?;

        if discovery.issuer != issuer {
            return Err("Auth0 discovery issuer did not match AUTH0_DOMAIN".to_owned());
        }
        if !discovery.jwks_uri.starts_with("https://") {
            return Err("Auth0 JWKS endpoint must use HTTPS".to_owned());
        }

        let keys = Self::download_keys(&client, &discovery.jwks_uri).await?;
        Ok(Self(Arc::new(Auth0Inner {
            issuer,
            audience: audience.to_owned(),
            jwks_uri: discovery.jwks_uri,
            client,
            keys: RwLock::new(keys),
            last_refresh: Mutex::new(None),
        })))
    }

    async fn download_keys(client: &Client, jwks_uri: &str) -> Result<JwkSet, String> {
        client
            .get(jwks_uri)
            .send()
            .await
            .map_err(|_| "could not reach Auth0 JWKS endpoint".to_owned())?
            .error_for_status()
            .map_err(|_| "Auth0 JWKS endpoint returned an error".to_owned())?
            .json()
            .await
            .map_err(|_| "Auth0 returned an invalid JWKS".to_owned())
    }

    async fn decoding_key(&self, kid: &str) -> Result<DecodingKey, ()> {
        if let Some(key) = self.key_for(kid).await {
            return Ok(key);
        }

        self.refresh_keys().await.map_err(|_| ())?;
        self.key_for(kid).await.ok_or(())
    }

    async fn key_for(&self, kid: &str) -> Option<DecodingKey> {
        let keys = self.0.keys.read().await;
        keys.find(kid)
            .and_then(|key| DecodingKey::try_from(key).ok())
    }

    async fn refresh_keys(&self) -> Result<(), String> {
        let mut last_refresh = self.0.last_refresh.lock().await;
        if last_refresh.is_some_and(|last| last.elapsed() < Duration::from_secs(30)) {
            return Ok(());
        }
        *last_refresh = Some(std::time::Instant::now());
        drop(last_refresh);

        let keys = Self::download_keys(&self.0.client, &self.0.jwks_uri).await?;
        *self.0.keys.write().await = keys;
        Ok(())
    }

    pub async fn verify_access_token(&self, token: &str) -> Result<VerifiedIdentity, ()> {
        let header = decode_header(token).map_err(|_| ())?;
        if header.alg != Algorithm::RS256 {
            return Err(());
        }
        let kid = header.kid.as_deref().ok_or(())?;
        let key = self.decoding_key(kid).await?;

        let subject = validate_access_token(token, &key, &self.0.issuer, &self.0.audience)?;

        Ok(VerifiedIdentity {
            issuer: self.0.issuer.clone(),
            subject,
        })
    }
}

fn validate_access_token(
    token: &str,
    key: &DecodingKey,
    issuer: &str,
    audience: &str,
) -> Result<String, ()> {
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[audience]);
    let claims = decode::<AccessTokenClaims>(token, key, &validation).map_err(|_| ())?;
    if claims.claims.sub.trim().is_empty() {
        return Err(());
    }
    Ok(claims.claims.sub)
}

#[derive(Debug, Clone)]
pub struct VerifiedIdentity {
    pub issuer: String,
    pub subject: String,
}

pub async fn require_user(
    State(state): State<ApiState>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let authenticator = state
        .authenticator
        .as_ref()
        .ok_or_else(ApiError::auth_unavailable)?;
    let token = bearer_token(&request).ok_or_else(ApiError::unauthorized)?;
    let identity = authenticator
        .verify_access_token(token)
        .await
        .map_err(|_| ApiError::unauthorized())?;
    let user_id =
        vestora_persistence::resolve_user_id(&state.pool, &identity.issuer, &identity.subject)
            .await
            .map_err(|error| {
                tracing::error!(%error, "could not resolve OIDC identity");
                ApiError::internal()
            })?;

    request.extensions_mut().insert(CurrentUser { id: user_id });
    Ok(next.run(request).await)
}

fn bearer_token(request: &Request<Body>) -> Option<&str> {
    let value = request.headers().get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") || token.trim().is_empty() {
        return None;
    }
    Some(token.trim())
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request};
    use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, encode};
    use serde::Serialize;

    use super::{bearer_token, validate_access_token};

    const ISSUER: &str = "https://vestora-test.auth0.com/";
    const AUDIENCE: &str = "https://api.vestora.test";

    #[derive(Serialize)]
    struct TestClaims<'a> {
        iss: &'a str,
        sub: &'a str,
        aud: &'a str,
        exp: u64,
    }

    fn signed_token(issuer: &str, audience: &str, subject: &str, expires_at: u64) -> String {
        let claims = TestClaims {
            iss: issuer,
            sub: subject,
            aud: audience,
            exp: expires_at,
        };
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("test-key".to_owned());
        let private_key =
            EncodingKey::from_rsa_pem(include_bytes!("../tests/fixtures/test-private.pem"))
                .expect("test private key is valid");
        encode(&header, &claims, &private_key).expect("test token can be signed")
    }

    #[test]
    fn bearer_token_requires_a_bearer_scheme_and_nonempty_token() {
        let request = Request::builder()
            .header("authorization", "Bearer example-token")
            .body(Body::empty())
            .unwrap();
        assert_eq!(bearer_token(&request), Some("example-token"));

        let request = Request::builder()
            .header("authorization", "Basic example-token")
            .body(Body::empty())
            .unwrap();
        assert_eq!(bearer_token(&request), None);

        let request = Request::builder()
            .header("authorization", "Bearer ")
            .body(Body::empty())
            .unwrap();
        assert_eq!(bearer_token(&request), None);
    }

    #[test]
    fn validates_signature_issuer_audience_and_expiry() {
        let public_key =
            DecodingKey::from_rsa_pem(include_bytes!("../tests/fixtures/test-public.pem"))
                .expect("test public key is valid");
        let valid = signed_token(ISSUER, AUDIENCE, "auth0|user-1", u64::MAX);
        assert_eq!(
            validate_access_token(&valid, &public_key, ISSUER, AUDIENCE).unwrap(),
            "auth0|user-1"
        );

        let wrong_issuer = signed_token("https://other.auth0.com/", AUDIENCE, "user-1", u64::MAX);
        assert!(validate_access_token(&wrong_issuer, &public_key, ISSUER, AUDIENCE).is_err());

        let wrong_audience = signed_token(ISSUER, "https://other-api.test", "user-1", u64::MAX);
        assert!(validate_access_token(&wrong_audience, &public_key, ISSUER, AUDIENCE).is_err());

        let expired = signed_token(ISSUER, AUDIENCE, "user-1", 1);
        assert!(validate_access_token(&expired, &public_key, ISSUER, AUDIENCE).is_err());
    }
}
