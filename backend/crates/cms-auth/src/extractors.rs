use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts, Request, State};
use axum::http::HeaderMap;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use cms_core::{Actor, CoreError, CoreResult};

use crate::debug::DebugAuthConfig;
use crate::token::extract_request_token;
use crate::{TokenVerifier, default_cookie_names, require_admin, require_admin_surface};

#[derive(Clone)]
enum AuthStrategy {
    Jwt {
        verifier: Arc<dyn TokenVerifier>,
        cookie_names: Vec<String>,
    },
    DebugBypass(DebugAuthConfig),
}

/// Shared authentication state injected into Axum routers via `FromRef`.
///
/// Hides whether identity comes from a verified host JWT (Bearer header or
/// cookie) or local-development Debug Auth Bypass.
#[derive(Clone)]
pub struct AuthContext {
    strategy: AuthStrategy,
}

impl AuthContext {
    pub fn new(verifier: Arc<dyn TokenVerifier>) -> Self {
        Self::with_cookie_names(verifier, default_cookie_names())
    }

    pub fn with_cookie_names(verifier: Arc<dyn TokenVerifier>, cookie_names: Vec<String>) -> Self {
        Self {
            strategy: AuthStrategy::Jwt {
                verifier,
                cookie_names,
            },
        }
    }

    pub fn debug_bypass(config: DebugAuthConfig) -> Self {
        Self {
            strategy: AuthStrategy::DebugBypass(config),
        }
    }

    pub fn is_debug_bypass(&self) -> bool {
        matches!(self.strategy, AuthStrategy::DebugBypass(_))
    }

    pub fn cookie_names(&self) -> &[String] {
        match &self.strategy {
            AuthStrategy::Jwt { cookie_names, .. } => cookie_names,
            AuthStrategy::DebugBypass(_) => &[],
        }
    }

    pub async fn resolve_optional_actor(&self, headers: &HeaderMap) -> CoreResult<Option<Actor>> {
        match &self.strategy {
            AuthStrategy::Jwt {
                verifier,
                cookie_names,
            } => {
                let Some(token) = extract_request_token(headers, cookie_names)? else {
                    return Ok(None);
                };
                let actor = verifier.verify(&token).await?;
                Ok(Some(actor))
            }
            AuthStrategy::DebugBypass(config) => config.resolve_actor(headers),
        }
    }

    pub async fn resolve_required_actor(&self, headers: &HeaderMap) -> CoreResult<Actor> {
        self.resolve_optional_actor(headers).await?.ok_or_else(|| {
            CoreError::Unauthorized(
                "missing authentication token (expected Authorization Bearer header or auth cookie)"
                    .into(),
            )
        })
    }
}

/// Request-extension wrapper storing an already-verified actor from surface
/// middleware so downstream extractors never verify the same JWT twice.
#[derive(Debug, Clone)]
struct VerifiedActor(Actor);

/// Axum middleware protecting the entire `blog/admin` route surface against
/// unauthenticated (401) and non-privileged (403) requests, caching the
/// verified `Actor` in request extensions for downstream extractors.
pub async fn require_admin_surface_middleware(
    State(auth): State<AuthContext>,
    mut request: Request,
    next: Next,
) -> Result<Response, CoreError> {
    let actor = auth.resolve_required_actor(request.headers()).await?;
    require_admin_surface(&actor)?;
    request.extensions_mut().insert(VerifiedActor(actor));
    Ok(next.run(request).await)
}

/// Extractor requiring an authenticated actor (from JWT header/cookie or Debug Auth Bypass).
#[derive(Debug, Clone)]
pub struct AuthenticatedUser(pub Actor);

impl<S> FromRequestParts<S> for AuthenticatedUser
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(cached) = parts.extensions.get::<VerifiedActor>() {
            return Ok(Self(cached.0.clone()));
        }
        let auth = AuthContext::from_ref(state);
        let actor = auth.resolve_required_actor(&parts.headers).await?;
        Ok(Self(actor))
    }
}

/// Extractor for public endpoints that optionally personalize behavior when
/// authenticated (e.g., `liked_by_me`). Fails closed with 401 if an invalid
/// Authorization header or invalid auth cookie is provided in JWT mode.
#[derive(Debug, Clone)]
pub struct OptionalUser(pub Option<Actor>);

impl<S> FromRequestParts<S> for OptionalUser
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(cached) = parts.extensions.get::<VerifiedActor>() {
            return Ok(Self(Some(cached.0.clone())));
        }
        let auth = AuthContext::from_ref(state);
        let actor = auth.resolve_optional_actor(&parts.headers).await?;
        Ok(Self(actor))
    }
}

/// Extractor requiring a verified actor belonging to a CMS administrator.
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

/// Extractor requiring a verified actor permitted on the `blog/admin` surface.
#[derive(Debug, Clone)]
pub struct RequireAdminSurface(pub Actor);

impl<S> FromRequestParts<S> for RequireAdminSurface
where
    AuthContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = CoreError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let AuthenticatedUser(actor) = AuthenticatedUser::from_request_parts(parts, state).await?;
        require_admin_surface(&actor)?;
        Ok(Self(actor))
    }
}
