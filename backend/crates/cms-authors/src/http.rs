use std::sync::Arc;

use axum::extract::{FromRef, Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use cms_auth::{AuthContext, AuthenticatedUser, RequireAdminSurface};
use cms_core::{CoreResult, ErrorResponse, ExternalUserId};
use utoipa::OpenApi;

use crate::{AuthorProfile, AuthorService, UpsertAuthorInput};

#[derive(OpenApi)]
#[openapi(
    paths(get_author, upsert_my_profile),
    components(schemas(AuthorProfile, UpsertAuthorInput))
)]
pub struct FrontAuthorsApiDoc;

#[derive(OpenApi)]
#[openapi(
    paths(admin_upsert_author),
    components(schemas(AuthorProfile, UpsertAuthorInput))
)]
pub struct AdminAuthorsApiDoc;

#[derive(Clone)]
struct AuthorsHttpState {
    service: Arc<AuthorService>,
    auth: AuthContext,
}

impl FromRef<AuthorsHttpState> for AuthContext {
    fn from_ref(state: &AuthorsHttpState) -> Self {
        state.auth.clone()
    }
}

/// Public and self-service author routes mounted under `blog/front`.
pub fn front_router(service: Arc<AuthorService>, auth: AuthContext) -> Router {
    let state = AuthorsHttpState { service, auth };

    Router::new()
        .route("/authors/{user_id}", get(get_author))
        .route("/authors/me", put(upsert_my_profile))
        .with_state(state)
}

/// Administrative author management routes mounted under `blog/admin`.
pub fn admin_router(service: Arc<AuthorService>, auth: AuthContext) -> Router {
    let state = AuthorsHttpState { service, auth };

    Router::new()
        .route("/authors/{user_id}", put(admin_upsert_author))
        .with_state(state)
}

/// Get public author profile metadata by host external user ID.
#[utoipa::path(
    get,
    path = "/authors/{user_id}",
    tag = "Front / Authors",
    params(("user_id" = String, Path, description = "Host application external user ID")),
    responses(
        (status = 200, description = "Public author profile", body = AuthorProfile),
        (status = 404, description = "Author not found", body = ErrorResponse)
    )
)]
async fn get_author(
    State(state): State<AuthorsHttpState>,
    Path(raw_user_id): Path<String>,
) -> CoreResult<Json<AuthorProfile>> {
    let user_id = ExternalUserId::new(raw_user_id)?;
    let profile = state.service.get_profile(&user_id).await?;
    Ok(Json(profile))
}

/// Create or update the authenticated actor's own public author profile.
#[utoipa::path(
    put,
    path = "/authors/me",
    tag = "Front / Authors",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = UpsertAuthorInput,
    responses(
        (status = 200, description = "Updated author profile", body = AuthorProfile),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
async fn upsert_my_profile(
    State(state): State<AuthorsHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Json(input): Json<UpsertAuthorInput>,
) -> CoreResult<Json<AuthorProfile>> {
    let target = actor.user_id.clone();
    let profile = state.service.upsert_profile(&actor, target, input).await?;
    Ok(Json(profile))
}

/// Create or update any author's public profile from the admin surface.
#[utoipa::path(
    put,
    path = "/authors/{user_id}",
    tag = "Admin / Authors",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("user_id" = String, Path, description = "Target host external user ID")),
    request_body = UpsertAuthorInput,
    responses(
        (status = 200, description = "Updated author profile", body = AuthorProfile),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse)
    )
)]
async fn admin_upsert_author(
    State(state): State<AuthorsHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(raw_user_id): Path<String>,
    Json(input): Json<UpsertAuthorInput>,
) -> CoreResult<Json<AuthorProfile>> {
    let target = ExternalUserId::new(raw_user_id)?;
    let profile = state.service.upsert_profile(&actor, target, input).await?;
    Ok(Json(profile))
}
