use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use cms_auth::{AuthContext, RequireAdminSurface};
use cms_core::{CoreResult, ErrorResponse, ExternalUserId, PageRequest, PageResponse, PostId};
use serde::Deserialize;
use utoipa::OpenApi;

use crate::{
    BlogService, CreatePostInput, Post, PostFilter, PostStatus, PostView, UpdatePostInput,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        list_published_posts,
        get_published_post_by_slug,
        get_published_post_by_id
    ),
    components(schemas(Post, PostStatus, PostView))
)]
pub struct FrontBlogApiDoc;

#[derive(OpenApi)]
#[openapi(
    paths(
        list_admin_posts,
        create_post,
        get_admin_post,
        update_post,
        delete_post
    ),
    components(schemas(Post, PostStatus, PostView, CreatePostInput, UpdatePostInput))
)]
pub struct AdminBlogApiDoc;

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
pub fn front_router(service: Arc<BlogService>) -> Router {
    Router::new()
        .route("/posts", get(list_published_posts))
        .route("/posts/slug/{slug}", get(get_published_post_by_slug))
        .route("/posts/{post_id}", get(get_published_post_by_id))
        .with_state(service)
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

/// List published blog posts (paginated) enriched with author metadata.
#[utoipa::path(
    get,
    path = "/posts",
    tag = "Front / Posts",
    params(PageRequest),
    responses(
        (status = 200, description = "Paginated published posts", body = PageResponse<PostView>)
    )
)]
async fn list_published_posts(
    State(service): State<Arc<BlogService>>,
    Query(page): Query<PageRequest>,
) -> CoreResult<Json<PageResponse<PostView>>> {
    let response = service.list_published(page).await?;
    Ok(Json(response))
}

/// Get a single published blog post by UUID.
#[utoipa::path(
    get,
    path = "/posts/{post_id}",
    tag = "Front / Posts",
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 200, description = "Published post with author info", body = PostView),
        (status = 404, description = "Post not found or not published", body = ErrorResponse)
    )
)]
async fn get_published_post_by_id(
    State(service): State<Arc<BlogService>>,
    Path(post_id): Path<PostId>,
) -> CoreResult<Json<PostView>> {
    let post = service.get_published_by_id(post_id).await?;
    Ok(Json(post))
}

/// Get a single published blog post by URL slug.
#[utoipa::path(
    get,
    path = "/posts/slug/{slug}",
    tag = "Front / Posts",
    params(("slug" = String, Path, description = "Post URL slug")),
    responses(
        (status = 200, description = "Published post with author info", body = PostView),
        (status = 404, description = "Post not found or not published", body = ErrorResponse)
    )
)]
async fn get_published_post_by_slug(
    State(service): State<Arc<BlogService>>,
    Path(slug): Path<String>,
) -> CoreResult<Json<PostView>> {
    let post = service.get_published_by_slug(&slug).await?;
    Ok(Json(post))
}

/// List blog posts across all statuses (draft, published, archived) for admins/editors.
#[utoipa::path(
    get,
    path = "/posts",
    tag = "Admin / Posts",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(
        ("status" = Option<PostStatus>, Query, description = "Optional post status filter"),
        ("author_id" = Option<String>, Query, description = "Optional host author user ID filter"),
        PageRequest
    ),
    responses(
        (status = 200, description = "Paginated posts", body = PageResponse<PostView>),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse)
    )
)]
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

/// Inspect any blog post (including drafts and archived posts) by UUID.
#[utoipa::path(
    get,
    path = "/posts/{post_id}",
    tag = "Admin / Posts",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 200, description = "Post details", body = PostView),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn get_admin_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.get_by_id_admin(&actor, id).await?;
    Ok(Json(post))
}

/// Create a new blog post (defaults to draft unless `status: "published"` is permitted).
#[utoipa::path(
    post,
    path = "/posts",
    tag = "Admin / Posts",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = CreatePostInput,
    responses(
        (status = 201, description = "Created blog post", body = PostView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 409, description = "Slug already exists", body = ErrorResponse)
    )
)]
async fn create_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Json(input): Json<CreatePostInput>,
) -> CoreResult<(StatusCode, Json<PostView>)> {
    let post = state.service.create_post(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(post)))
}

/// Edit an existing blog post or transition its publication status.
#[utoipa::path(
    patch,
    path = "/posts/{post_id}",
    tag = "Admin / Posts",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    request_body = UpdatePostInput,
    responses(
        (status = 200, description = "Updated blog post", body = PostView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse),
        (status = 409, description = "Slug already exists", body = ErrorResponse)
    )
)]
async fn update_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
    Json(input): Json<UpdatePostInput>,
) -> CoreResult<Json<PostView>> {
    let post = state.service.update_post(&actor, id, input).await?;
    Ok(Json(post))
}

/// Delete a blog post permanently.
#[utoipa::path(
    delete,
    path = "/posts/{post_id}",
    tag = "Admin / Posts",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("post_id" = PostId, Path, description = "Blog post UUID")),
    responses(
        (status = 204, description = "Post deleted"),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Post not found", body = ErrorResponse)
    )
)]
async fn delete_post(
    State(state): State<BlogHttpState>,
    RequireAdminSurface(actor): RequireAdminSurface,
    Path(id): Path<PostId>,
) -> CoreResult<StatusCode> {
    state.service.delete_post(&actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
