use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use cms_auth::debug::{HEADER_DEBUG_ANONYMOUS, HEADER_DEBUG_ROLES, HEADER_DEBUG_USER_ID};
use cms_auth::test_utils::{exp_in_future, sign_hs256};
use cms_auth::{AuthContext, DebugAuthConfig, JwtConfig, JwtTokenVerifier, TokenVerifier};
use cms_db::InMemoryDatabase;
use cms_server::{AppModules, BaseUrl, RouterOptions, build_router};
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
    build_router(modules, &RouterOptions::new(base_url)).unwrap()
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

async fn send_request(
    app: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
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

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    match bearer {
        Some(token) => {
            let auth_val = format!("Bearer {token}");
            send_request(app, method, uri, &[("authorization", &auth_val)], body).await
        }
        None => send_request(app, method, uri, &[], body).await,
    }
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

    // Draft must also reject front-surface likes and comments
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/blog/front/posts/{post_id}/likes"),
        Some(&reader_jwt),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/blog/front/posts/{post_id}/comments"),
        Some(&reader_jwt),
        Some(json!({ "body": "Commenting on unpublished draft" })),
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

#[tokio::test]
async fn custom_base_url_mounts_surfaces_and_accepts_cookie_jwt_with_is_admin() {
    let db = Arc::new(InMemoryDatabase::default());
    let verifier: Arc<dyn TokenVerifier> =
        Arc::new(JwtTokenVerifier::new(JwtConfig::hs256(TEST_SECRET)).unwrap());
    let auth = AuthContext::with_cookie_names(verifier, vec!["host_jwt".into()]);
    let modules = AppModules::in_memory(db, auth);
    let base_url = BaseUrl::parse("https://shop.example.com/api").unwrap();
    let app = build_router(
        modules,
        &RouterOptions {
            base_url,
            cors_origins: vec!["https://shop.example.com".to_owned()],
            docs_enabled: true,
        },
    )
    .unwrap();

    let cookie_admin = sign_hs256(
        TEST_SECRET,
        &json!({
            "sub": "host-admin-7",
            "is_admin": true,
            "exp": exp_in_future(3600),
        }),
    );
    let cookie_header = format!("theme=light; host_jwt={cookie_admin}");

    let (status, me) = send_request(
        &app,
        Method::GET,
        "/api/blog/admin/auth/me",
        &[("cookie", &cookie_header)],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["actor"]["user_id"], "host-admin-7");
    assert_eq!(me["actor"]["is_admin"], true);

    let (status, created) = send_request(
        &app,
        Method::POST,
        "/api/blog/admin/posts",
        &[("cookie", &cookie_header)],
        Some(json!({
            "title": "Cookie Auth Post",
            "body": "Published via cookie JWT",
            "status": "published"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let slug = created["slug"].as_str().unwrap();

    let (status, public_post) = send_request(
        &app,
        Method::GET,
        &format!("/api/blog/front/posts/slug/{slug}"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(public_post["title"], "Cookie Auth Post");

    // Unprefixed path must not match when CMS_BASE_URL has /api prefix
    let (status, _) = send_request(&app, Method::GET, "/blog/front/posts", &[], None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn scoped_editor_enters_admin_surface_but_respects_action_permissions() {
    let app = test_app();
    let editor_jwt = sign_hs256(
        TEST_SECRET,
        &json!({
            "sub": "editor-1",
            "roles": ["member"],
            "permissions": ["cms:posts:create"],
            "exp": exp_in_future(3600),
        }),
    );

    // Allowed onto admin surface and allowed to create draft
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/blog/admin/posts",
        Some(&editor_jwt),
        Some(json!({ "title": "Draft By Editor", "body": "Work in progress" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let post_id = created["id"].as_str().unwrap();

    // Forbidden to publish without PostPublish permission
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/blog/admin/posts",
        Some(&editor_jwt),
        Some(json!({
            "title": "Direct Publish",
            "body": "Should fail",
            "status": "published"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Forbidden to delete without PostDeleteAny permission
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/blog/admin/posts/{post_id}"),
        Some(&editor_jwt),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn debug_auth_bypass_skips_cookie_and_jwt_and_allows_dev_overrides() {
    let db = Arc::new(InMemoryDatabase::default());
    let auth = AuthContext::debug_bypass(DebugAuthConfig::default());
    let modules = AppModules::in_memory(db, auth);
    let base_url = BaseUrl::parse("").unwrap();
    let app = build_router(modules, &RouterOptions::new(base_url)).unwrap();

    // Works without JWT or valid cookie (even with garbage cookie present)
    let (status, created) = send_request(
        &app,
        Method::POST,
        "/blog/admin/posts",
        &[("cookie", "access_token=broken.jwt.value")],
        Some(json!({
            "title": "Debug Bypass Post",
            "body": "Created without real auth",
            "status": "published"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["author_id"], "debug-admin");
    let post_id = created["id"].as_str().unwrap();

    // Override to non-admin member -> 403 on blog/admin, 200 on blog/front/auth/me
    let (status, _) = send_request(
        &app,
        Method::GET,
        "/blog/admin/auth/me",
        &[
            (HEADER_DEBUG_USER_ID, "reader-7"),
            (HEADER_DEBUG_ROLES, "member"),
        ],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, front_me) = send_request(
        &app,
        Method::GET,
        "/blog/front/auth/me",
        &[
            (HEADER_DEBUG_USER_ID, "reader-7"),
            (HEADER_DEBUG_ROLES, "member"),
        ],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(front_me["debug_bypass"], true);
    assert_eq!(front_me["actor"]["user_id"], "reader-7");
    assert_eq!(front_me["actor"]["is_admin"], false);

    // Simulate anonymous visitor even in debug mode
    let (status, _) = send_request(
        &app,
        Method::GET,
        "/blog/front/auth/me",
        &[(HEADER_DEBUG_ANONYMOUS, "true")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, likes) = send_request(
        &app,
        Method::GET,
        &format!("/blog/front/posts/{post_id}/likes"),
        &[(HEADER_DEBUG_ANONYMOUS, "true")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(likes["liked_by_me"], false);

    // OpenAPI info description warns when Debug Auth Bypass is active
    let (status, spec) =
        send_request(&app, Method::GET, "/blog/docs/openapi.json", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    let description = spec["info"]["description"].as_str().unwrap();
    assert!(description.contains("CMS_DEBUG_SKIP_AUTH=true"));
}

#[tokio::test]
async fn swagger_ui_and_openapi_spec_reflect_base_url_and_security_schemes() {
    let db = Arc::new(InMemoryDatabase::default());
    let verifier: Arc<dyn TokenVerifier> =
        Arc::new(JwtTokenVerifier::new(JwtConfig::hs256(TEST_SECRET)).unwrap());
    let auth = AuthContext::with_cookie_names(verifier, vec!["host_jwt".into()]);
    let modules = AppModules::in_memory(db, auth);
    let base_url = BaseUrl::parse("https://shop.example.com/api").unwrap();
    let app = build_router(modules, &RouterOptions::new(base_url)).unwrap();

    // Swagger UI handles both `/docs` (redirect or 200) and `/docs/` (200 HTML)
    let no_slash_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/blog/docs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        no_slash_response.status().is_success() || no_slash_response.status().is_redirection(),
        "expected /api/blog/docs without trailing slash to succeed or redirect, got {}",
        no_slash_response.status()
    );

    // Swagger UI HTML is served under `{base_url}/blog/docs/`
    let ui_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/blog/docs/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ui_response.status(), StatusCode::OK);
    let html_bytes = ui_response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(html_bytes.to_vec()).unwrap();
    assert!(html.to_ascii_lowercase().contains("swagger"));

    // OpenAPI 3 JSON schema contains dynamically prefixed paths and both security schemes
    let (status, spec) =
        send_request(&app, Method::GET, "/api/blog/docs/openapi.json", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(spec["openapi"].as_str().unwrap().starts_with("3."));

    let paths = spec["paths"].as_object().unwrap();
    for expected in [
        "/api/blog/front/auth/me",
        "/api/blog/front/posts",
        "/api/blog/front/posts/slug/{slug}",
        "/api/blog/front/posts/{post_id}",
        "/api/blog/front/posts/{post_id}/comments",
        "/api/blog/front/posts/{post_id}/likes",
        "/api/blog/front/authors/{user_id}",
        "/api/blog/front/authors/me",
        "/api/blog/admin/auth/me",
        "/api/blog/admin/posts",
        "/api/blog/admin/posts/{post_id}",
        "/api/blog/admin/authors/{user_id}",
        "/api/blog/admin/comments/{comment_id}",
        "/health/live",
        "/health/ready",
    ] {
        assert!(
            paths.contains_key(expected),
            "missing expected OpenAPI path: {expected}"
        );
    }

    let schemes = &spec["components"]["securitySchemes"];
    assert_eq!(schemes["bearer_auth"]["type"], "http");
    assert_eq!(schemes["bearer_auth"]["scheme"], "bearer");
    assert_eq!(schemes["cookie_auth"]["type"], "apiKey");
    assert_eq!(schemes["cookie_auth"]["in"], "cookie");
    assert_eq!(schemes["cookie_auth"]["name"], "host_jwt");
}

#[tokio::test]
async fn swagger_ui_returns_404_when_disabled() {
    let db = Arc::new(InMemoryDatabase::default());
    let verifier: Arc<dyn TokenVerifier> =
        Arc::new(JwtTokenVerifier::new(JwtConfig::hs256(TEST_SECRET)).unwrap());
    let modules = AppModules::in_memory(db, AuthContext::new(verifier));
    let mut options = RouterOptions::new(BaseUrl::parse("").unwrap());
    options.docs_enabled = false;
    let app = build_router(modules, &options).unwrap();

    let (status, _) = send_request(&app, Method::GET, "/blog/docs/openapi.json", &[], None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send_request(&app, Method::GET, "/blog/docs/", &[], None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
