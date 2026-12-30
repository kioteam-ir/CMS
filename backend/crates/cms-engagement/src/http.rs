use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use cms_auth::{AuthContext, AuthenticatedUser, OptionalUser, RequireAdminSurface};
use cms_core::{CommentId, CoreResult, ErrorResponse, PageRequest, PageResponse, PostId};
use utoipa::OpenApi;

use crate::{
    Comment, CommentView, CreateCommentInput, EngagementService, LikeStatus, UpdateCommentInput,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        list_comments,
        add_comment,
        edit_comment,
        delete_comment,
        get_likes,
        like_post,
        unlike_post
    ),
    components(schemas(
        Comment,
        CommentView,
        CreateCommentInput,
        UpdateCommentInput,
        LikeStatus
    ))
)]
pub struct FrontEngagementApiDoc;

#[derive(OpenApi)]
#[openapi(
    paths(admin_edit_comment, admin_delete_comment),
    components(schemas(Comment, CommentView, UpdateCommentInput))
)]
pub struct AdminEngagementApiDoc;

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

/// List comments on a post (paginated) enriched with author metadata.
#[utoipa::path(
    get,
    path = "/posts/{post_id}/comments",
    tag = "Front / Comments",
    params(
        ("post_id" = PostId, Path, description = "Blog post UUID"),
        PageRequest
    ),
    responses(
        (status = 200, description = "Paginated post comments", body = PageResponse<CommentView>),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn list_comments(
    State(state): State<EngagementHttpState>,
    Path(post_id): Path<PostId>,
    Query(page): Query<PageRequest>,
) -> CoreResult<Json<PageResponse<CommentView>>> {
    let response = state.service.list_comments(post_id, page).await?;
    Ok(Json(response))
}

/// Add a new comment on a blog post.
#[utoipa::path(
    post,
    path = "/posts/{post_id}/comments",
    tag = "Front / Comments",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    request_body = CreateCommentInput,
    responses(
        (status = 201, description = "Created comment", body = CommentView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn add_comment(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
    Json(input): Json<CreateCommentInput>,
) -> CoreResult<(StatusCode, Json<CommentView>)> {
    let comment = state.service.add_comment(&actor, post_id, input).await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

/// Edit your own comment (or moderate with `comment_moderate` permission).
#[utoipa::path(
    patch,
    path = "/comments/{comment_id}",
    tag = "Front / Comments",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("comment_id" = CommentId, Path, description = "Comment UUID")),
    request_body = UpdateCommentInput,
    responses(
        (status = 200, description = "Updated comment", body = CommentView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Comment not found", body = ErrorResponse)
    )
)]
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

/// Delete your own comment (or moderate with `comment_moderate` permission).
#[utoipa::path(
    delete,
    path = "/comments/{comment_id}",
    tag = "Front / Comments",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("comment_id" = CommentId, Path, description = "Comment UUID")),
    responses(
        (status = 204, description = "Comment deleted"),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Comment not found", body = ErrorResponse)
    )
)]
async fn delete_comment(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(comment_id): Path<CommentId>,
) -> CoreResult<StatusCode> {
    state.service.delete_comment(&actor, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Edit any comment from the admin moderation surface.
#[utoipa::path(
    patch,
    path = "/comments/{comment_id}",
    tag = "Admin / Comments",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("comment_id" = CommentId, Path, description = "Comment UUID")),
    request_body = UpdateCommentInput,
    responses(
        (status = 200, description = "Moderated comment", body = CommentView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Comment not found", body = ErrorResponse)
    )
)]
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

/// Delete any comment from the admin moderation surface.
#[utoipa::path(
    delete,
    path = "/comments/{comment_id}",
    tag = "Admin / Comments",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("comment_id" = CommentId, Path, description = "Comment UUID")),
    responses(
        (status = 204, description = "Comment deleted"),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Comment not found", body = ErrorResponse)
    )
)]
async fn admin_delete_comment(
    State(state): State<EngagementHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(comment_id): Path<CommentId>,
) -> CoreResult<StatusCode> {
    state.service.delete_comment(&actor, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Get total like count and whether the current caller liked the post.
#[utoipa::path(
    get,
    path = "/posts/{post_id}/likes",
    tag = "Front / Likes",
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 200, description = "Post like summary", body = LikeStatus),
        (status = 401, description = "Invalid auth token provided", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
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

/// Like a blog post (idempotent).
#[utoipa::path(
    post,
    path = "/posts/{post_id}/likes",
    tag = "Front / Likes",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 200, description = "Updated post like summary", body = LikeStatus),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn like_post(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<LikeStatus>> {
    let status = state.service.like_post(&actor, post_id).await?;
    Ok(Json(status))
}

/// Remove your like from a blog post (idempotent).
#[utoipa::path(
    delete,
    path = "/posts/{post_id}/likes",
    tag = "Front / Likes",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 200, description = "Updated post like summary", body = LikeStatus),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn unlike_post(
    State(state): State<EngagementHttpState>,
    AuthenticatedUser(actor): AuthenticatedUser,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<LikeStatus>> {
    let status = state.service.unlike_post(&actor, post_id).await?;
    Ok(Json(status))
}
