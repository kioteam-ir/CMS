use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use cms_auth::{AuthContext, RequireAdminSurface};
use cms_core::{CoreResult, ExternalUserId, PageRequest, PageResponse, PostId};
use serde::Deserialize;

use crate::{BlogService, CreatePostInput, PostFilter, PostStatus, PostView, UpdatePostInput};

#[derive(Clone)]
struct BlogHttpState {
    service: Arc<BlogService>,
    auth: AuthContext,
}

impl FromRef<BlogHttpState> for AuthContext {
    fn from_ref(state: &BlogHttpState) -> Self {
        state.auth.clone()
    }
}

#[derive(Debug, Deserialize)]
struct AdminListQuery {
    #[serde(default)]
    status: Option<PostStatus>,
    #[serde(default)]
    author_id: Option<ExternalUserId>,
    #[serde(flatten)]
    page: PageRequest,
}

/// Public reading routes mounted under `blog/front`.
pub fn front_router(service: Arc<BlogService>, auth: AuthContext) -> Router {
    let state = BlogHttpState { service, auth };

    Router::new()
        .route("/posts", get(list_published_posts))
        .route("/posts/slug/{slug}", get(get_published_post_by_slug))
        .route("/posts/{post_id}", get(get_published_post_by_id))
        .with_state(state)
}

/// Editorial and admin CRUD routes mounted under `blog/admin`.
pub fn admin_router(service: Arc<BlogService>, auth: AuthContext) -> Router {
    let state = BlogHttpState { service, auth };

    Router::new()
        .route("/posts", get(list_admin_posts).post(create_post))
        .route(
            "/posts/{post_id}",
            get(get_admin_post).patch(update_post).delete(delete_post),
        )
        .with_state(state)
}

async fn list_published_posts(
    State(state): State<BlogHttpState>,
    Query(page): Query<PageRequest>,
) -> CoreResult<Json<PageResponse<PostView>>> {
    let response = state.service.list_published(page).await?;
    Ok(Json(response))
}

async fn get_published_post_by_id(
    State(state): State<BlogHttpState>,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.get_published_by_id(post_id).await?;
    Ok(Json(post))
}

async fn get_published_post_by_slug(
    State(state): State<BlogHttpState>,
    Path(slug): Path<String>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.get_published_by_slug(&slug).await?;
    Ok(Json(post))
}

async fn list_admin_posts(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Query(query): Query<AdminListQuery>,
) -> CoreResult<Json<PageResponse<PostView>>> {
    let filter = PostFilter {
        status: query.status,
        author_id: query.author_id,
    };
    let response = state.service.list_admin(&actor, filter, query.page).await?;
    Ok(Json(response))
}

async fn get_admin_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.get_by_id_admin(&actor, id).await?;
    Ok(Json(post))
}

async fn create_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Json(input): Json<CreatePostInput>,
) -> CoreResult<(StatusCode, Json<PostView>)> {
    let post = state.service.create_post(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(post)))
}

async fn update_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
    Json(input): Json<UpdatePostInput>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.update_post(&actor, id, input).await?;
    Ok(Json(post))
}

async fn delete_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
) -> CoreResult<StatusCode> {
    state.service.delete_post(&actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
