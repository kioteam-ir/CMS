use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use cms_auth::{AuthContext, AuthenticatedUser, OptionalUser, RequireAdminSurface};
use cms_core::{CommentId, CoreResult, PageRequest, PageResponse, PostId};

use crate::{CommentView, CreateCommentInput, EngagementService, LikeStatus, UpdateCommentInput};

#[derive(Clone)]
struct EngagementHttpState {
    service: Arc<EngagementService>,
    auth: AuthContext,
}

impl FromRef<EngagementHttpState> for AuthContext {
    fn from_ref(state: &EngagementHttpState) -> Self {
        state.auth.clone()
    }
}

/// Reader and member engagement routes mounted under `blog/front`.
pub fn front_router(service: Arc<EngagementService>, auth: AuthContext) -> Router {
    let state = EngagementHttpState { service, auth };

    Router::new()
        .route(
            "/posts/{post_id}/comments",
            get(list_comments).post(add_comment),
        )
        .route(
            "/comments/{comment_id}",
            patch(edit_comment).delete(delete_comment),
        )
        .route(
            "/posts/{post_id}/likes",
            get(get_likes).post(like_post).delete(unlike_post),
        )
        .with_state(state)
}

/// Comment moderation routes mounted under `blog/admin`.
pub fn admin_router(service: Arc<EngagementService>, auth: AuthContext) -> Router {
    let state = EngagementHttpState { service, auth };

    Router::new()
        .route(
            "/comments/{comment_id}",
            patch(admin_edit_comment).delete(admin_delete_comment),
        )
        .with_state(state)
}

async fn list_comments(
    State(state): State<EngagementHttpState>,
    Path(post_id): Path<PostId>,
    Query(page): Query<PageRequest>,
) -> CoreResult<Json<PageResponse<CommentView>>> {
    let response = state.service.list_comments(post_id, page).await?;
    Ok(Json(response))
}

async fn add_comment(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
    Json(input): Json<CreateCommentInput>,
) -> CoreResult<(StatusCode, Json<CommentView>)> {
    let comment = state.service.add_comment(&actor, post_id, input).await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

async fn edit_comment(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(comment_id): Path<CommentId>,
    Json(input): Json<UpdateCommentInput>,
) -> CoreResult<Json<CommentView>> {
    let comment = state
        .service
        .edit_comment(&actor, comment_id, input)
        .await?;
    Ok(Json(comment))
}

async fn delete_comment(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(comment_id): Path<CommentId>,
) -> CoreResult<StatusCode> {
    state.service.delete_comment(&actor, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn admin_edit_comment(
    State(state): State<EngagementHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(comment_id): Path<CommentId>,
    Json(input): Json<UpdateCommentInput>,
) -> CoreResult<Json<CommentView>> {
    let comment = state
        .service
        .edit_comment(&actor, comment_id, input)
        .await?;
    Ok(Json(comment))
}

async fn admin_delete_comment(
    State(state): State<EngagementHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(comment_id): Path<CommentId>,
) -> CoreResult<StatusCode> {
    state.service.delete_comment(&actor, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_likes(
    State(state): State<EngagementHttpState>,
    OptionalUser(actor): OptionalUser,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<LikeStatus>> {
    let status = state
        .service
        .get_like_status(post_id, actor.as_ref())
        .await?;
    Ok(Json(status))
}

async fn like_post(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<LikeStatus>> {
    let status = state.service.like_post(&actor, post_id).await?;
    Ok(Json(status))
}

async fn unlike_post(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<LikeStatus>> {
    let status = state.service.unlike_post(&actor, post_id).await?;
    Ok(Json(status))
}
