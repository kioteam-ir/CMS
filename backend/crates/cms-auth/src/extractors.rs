use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use cms_core::{Actor, CoreError};

use crate::{TokenVerifier, require_admin};

/// Shared authentication state injected into Axum routers via `FromRef`.
#[derive(Clone)]
pub struct AuthContext {
    verifier: Arc<dyn TokenVerifier>,
}

impl AuthContext {
    pub fn new(verifier: Arc<dyn TokenVerifier>) -> Self {
        Self { verifier }
    }

    pub fn verifier(&self) -> &Arc<dyn TokenVerifier> {
        &self.verifier
    }
}

/// Extractor requiring a valid `Authorization: Bearer <jwt>` header.
#[derive(Debug, Clone)]
pub struct AuthenticatedUser(pub Actor);

impl<S> FromRequestParts<S> for AuthenticatedUser
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let auth = AuthContext::from_ref(state);
        let token = extract_bearer_token(parts)?
            .ok_or_else(|| CoreError::Unauthorized("missing Authorization Bearer token".into()))?;
        let actor = auth.verifier.verify(token).await?;
        Ok(Self(actor))
    }
}

/// Extractor for public endpoints that optionally personalize behavior when
/// authenticated (e.g., `liked_by_me`). Fails closed with 401 if an invalid
/// Authorization header is explicitly provided.
#[derive(Debug, Clone)]
pub struct OptionalUser(pub Option<Actor>);

impl<S> FromRequestParts<S> for OptionalUser
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Some(token) = extract_bearer_token(parts)? else {
            return Ok(Self(None));
        };
        let auth = AuthContext::from_ref(state);
        let actor = auth.verifier.verify(token).await?;
        Ok(Self(Some(actor)))
    }
}

/// Extractor requiring a verified JWT belonging to a CMS administrator.
#[derive(Debug, Clone)]
pub struct RequireAdmin(pub Actor);

impl<S> FromRequestParts<S> for RequireAdmin
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let AuthenticatedUser(actor) = AuthenticatedUser::from_request_parts(parts, state).await?;
        require_admin(&actor)?;
        Ok(Self(actor))
    }
}

fn extract_bearer_token(parts: &Parts) -> Result<Option<&str>, CoreError> {
    let Some(header_value) = parts.headers.get(AUTHORIZATION) else {
        return Ok(None);
    };
    let raw = header_value
        .to_str()
        .map_err(|_| CoreError::Unauthorized("invalid Authorization header encoding".into()))?;

    let mut split = raw.splitn(2, ' ');
    let scheme = split.next().unwrap_or_default();
    let token = split.next().map(str::trim).unwrap_or_default();

    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
        return Err(CoreError::Unauthorized(
            "Authorization header must use 'Bearer <token>' format".into(),
        ));
    }

    Ok(Some(token))
}
