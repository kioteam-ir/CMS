use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use cms_core::{Actor, CoreError};

use crate::token::extract_request_token;
use crate::{TokenVerifier, default_cookie_names, require_admin};

/// Shared authentication state injected into Axum routers via `FromRef`.
#[derive(Clone)]
pub struct AuthContext {
    verifier: Arc<dyn TokenVerifier>,
    cookie_names: Vec<String>,
}

impl AuthContext {
    pub fn new(verifier: Arc<dyn TokenVerifier>) -> Self {
        Self {
            verifier,
            cookie_names: default_cookie_names(),
        }
    }

    pub fn with_cookie_names(verifier: Arc<dyn TokenVerifier>, cookie_names: Vec<String>) -> Self {
        Self {
            verifier,
            cookie_names,
        }
    }

    pub fn verifier(&self) -> &Arc<dyn TokenVerifier> {
        &self.verifier
    }

    pub fn cookie_names(&self) -> &[String] {
        &self.cookie_names
    }
}

/// Extractor requiring a valid JWT from `Authorization: Bearer <jwt>` or a configured cookie.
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
        let token =
            extract_request_token(&parts.headers, &auth.cookie_names)?.ok_or_else(|| {
                CoreError::Unauthorized(
                "missing authentication token (expected Authorization Bearer header or auth cookie)"
                    .into(),
            )
            })?;
        let actor = auth.verifier.verify(&token).await?;
        Ok(Self(actor))
    }
}

/// Extractor for public endpoints that optionally personalize behavior when
/// authenticated (e.g., `liked_by_me`). Fails closed with 401 if an invalid
/// Authorization header or invalid auth cookie is provided.
#[derive(Debug, Clone)]
pub struct OptionalUser(pub Option<Actor>);

impl<S> FromRequestParts<S> for OptionalUser
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let auth = AuthContext::from_ref(state);
        let Some(token) = extract_request_token(&parts.headers, &auth.cookie_names)? else {
            return Ok(Self(None));
        };
        let actor = auth.verifier.verify(&token).await?;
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
