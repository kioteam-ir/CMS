use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use cms_auth::test_utils::{exp_in_future, sign_hs256};
use cms_auth::{AuthContext, JwtConfig, JwtTokenVerifier, TokenVerifier};
use cms_db::InMemoryDatabase;
use cms_server::{AppModules, BaseUrl, build_router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const TEST_SECRET: &str = "integration-test-host-jwt-secret";

fn test_app() -> Router {
    let db = Arc::new(InMemoryDatabase::default());
    let verifier: Arc<dyn TokenVerifier> =
        Arc::new(JwtTokenVerifier::new(JwtConfig::hs256(TEST_SECRET)).unwrap());
    let modules = AppModules::in_memory(db, AuthContext::new(verifier));
    let base_url = BaseUrl::parse("").unwrap();
    build_router(modules, &base_url, &["*".to_owned()]).unwrap()
}

fn admin_token(user_id: &str) -> String {
    sign_hs256(
        TEST_SECRET,
        &json!({
            "sub": user_id,
            "roles": ["admin"],
            "name": "Admin User",
            "exp": exp_in_future(3600),
        }),
    )
}

fn member_token(user_id: &str) -> String {
    sign_hs256(
        TEST_SECRET,
        &json!({
            "sub": user_id,
            "roles": ["member"],
            "name": "Regular Member",
            "exp": exp_in_future(3600),
        }),
    )
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }

    let request = match body {
        Some(payload) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };

    (status, json)
}

#[tokio::test]
async fn health_endpoints_respond_ok() {
    let app = test_app();

    let (status, body) = send_json(&app, Method::GET, "/health/live", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    let (status, body) = send_json(&app, Method::GET, "/health/ready", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
}

#[tokio::test]
async fn enforces_jwt_auth_and_admin_permissions_on_blog_crud() {
    let app = test_app();

    // Unauthenticated request -> 401
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/blog/admin/posts",
        None,
        Some(json!({ "title": "Unauthorized", "body": "Nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Authenticated regular member -> 403
    let user_jwt = member_token("user-10");
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/blog/admin/posts",
        Some(&user_jwt),
        Some(json!({ "title": "Forbidden", "body": "Nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn full_modular_flow_author_blog_likes_and_comments() {
    let app = test_app();
    let admin_jwt = admin_token("author-1");
    let reader_jwt = member_token("reader-1");
    let other_reader_jwt = member_token("reader-2");

    // 1. Author configures public display metadata
    let (status, author) = send_json(
        &app,
        Method::PUT,
        "/blog/front/authors/me",
        Some(&admin_jwt),
        Some(json!({
            "display_name": "Ali Rezaei",
            "bio": "Systems engineer writing about Rust"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(author["display_name"], "Ali Rezaei");

    // 2. Admin creates a draft blog post
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/blog/admin/posts",
        Some(&admin_jwt),
        Some(json!({
            "title": "Modular Rust CMS",
            "body": "Initial draft content"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let post_id = created["id"].as_str().unwrap().to_owned();
    let slug = created["slug"].as_str().unwrap().to_owned();
    assert_eq!(created["status"], "draft");

    // Draft must not be visible publicly yet
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/blog/front/posts/slug/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 3. Admin edits & publishes the post
    let (status, updated) = send_json(
        &app,
        Method::PATCH,
        &format!("/blog/admin/posts/{post_id}"),
        Some(&admin_jwt),
        Some(json!({
            "body": "Updated and published content",
            "status": "published"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["status"], "published");

    // 4. Anonymous visitor views post and sees enriched author details
    let (status, public_post) = send_json(
        &app,
        Method::GET,
        &format!("/blog/front/posts/slug/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(public_post["author"]["display_name"], "Ali Rezaei");

    // 5. Authenticated reader likes the post (idempotent) and checks status
    let (status, like_res) = send_json(
        &app,
        Method::POST,
        &format!("/blog/front/posts/{post_id}/likes"),
        Some(&reader_jwt),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(like_res["total_likes"], 1);
    assert_eq!(like_res["liked_by_me"], true);

    let (status, anon_likes) = send_json(
        &app,
        Method::GET,
        &format!("/blog/front/posts/{post_id}/likes"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(anon_likes["total_likes"], 1);
    assert_eq!(anon_likes["liked_by_me"], false);

    // 6. Authenticated reader posts & edits a comment
    let (status, comment) = send_json(
        &app,
        Method::POST,
        &format!("/blog/front/posts/{post_id}/comments"),
        Some(&reader_jwt),
        Some(json!({ "body": "Great architecture!" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let comment_id = comment["id"].as_str().unwrap().to_owned();

    // Another regular member cannot edit someone else's comment -> 403
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/blog/front/comments/{comment_id}"),
        Some(&other_reader_jwt),
        Some(json!({ "body": "Hijacked" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Original commenter can edit their own comment -> 200
    let (status, edited_comment) = send_json(
        &app,
        Method::PATCH,
        &format!("/blog/front/comments/{comment_id}"),
        Some(&reader_jwt),
        Some(json!({ "body": "Great modular architecture!" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited_comment["is_edited"], true);
    assert_eq!(edited_comment["body"], "Great modular architecture!");

    // 7. Admin deletes the post -> 204
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/blog/admin/posts/{post_id}"),
        Some(&admin_jwt),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
