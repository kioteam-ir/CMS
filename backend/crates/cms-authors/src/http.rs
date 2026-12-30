use std::sync::Arc;

use axum::extract::{FromRef, Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use cms_auth::{AuthContext, AuthenticatedUser, RequireAdminSurface};
use cms_core::{CoreResult, ExternalUserId};

use crate::{AuthorProfile, AuthorService, UpsertAuthorInput};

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

async fn get_author(
    State(state): State<AuthorsHttpState>,
    Path(raw_user_id): Path<String>,
) -> CoreResult<Json<AuthorProfile>> {
    let user_id = ExternalUserId::new(raw_user_id)?;
    let profile = state.service.get_profile(&user_id).await?;
    Ok(Json(profile))
}

async fn upsert_my_profile(
    State(state): State<AuthorsHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Json(input): Json<UpsertAuthorInput>,
) -> CoreResult<Json<AuthorProfile>> {
    let target = actor.user_id.clone();
    let profile = state.service.upsert_profile(&actor, target, input).await?;
    Ok(Json(profile))
}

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
