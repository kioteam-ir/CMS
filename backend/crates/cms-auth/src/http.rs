use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use cms_core::{Actor, ErrorResponse};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

use crate::{AuthContext, AuthenticatedUser, RequireAdminSurface};

/// OpenAPI security scheme identifier for `Authorization: Bearer <jwt>`.
pub const SECURITY_BEARER: &str = "bearer_auth";
/// OpenAPI security scheme identifier for host JWT cookies.
pub const SECURITY_COOKIE: &str = "cookie_auth";

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthIdentityResponse {
    pub actor: Actor,
    pub debug_bypass: bool,
}

#[derive(OpenApi)]
#[openapi(paths(front_me), components(schemas(AuthIdentityResponse)))]
pub struct FrontAuthApiDoc;

#[derive(OpenApi)]
#[openapi(paths(admin_me), components(schemas(AuthIdentityResponse)))]
pub struct AdminAuthApiDoc;

/// Front-surface auth endpoints mounted under `blog/front`.
pub fn front_router(auth: AuthContext) -> Router {
    Router::new()
        .route("/auth/me", get(front_me))
        .with_state(auth)
}

/// Admin-surface auth endpoints mounted under `blog/admin`.
pub fn admin_router(auth: AuthContext) -> Router {
    Router::new()
        .route("/auth/me", get(admin_me))
        .with_state(auth)
}

/// Inspect the currently authenticated actor on the front surface.
#[utoipa::path(
    get,
    path = "/auth/me",
    tag = "Front / Auth",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Authenticated actor identity", body = AuthIdentityResponse),
        (status = 401, description = "Missing or invalid JWT", body = ErrorResponse)
    )
)]
async fn front_me(
    State(auth): State<AuthContext>,
    AuthenticatedUser(actor): AuthenticatedUser,
) -> Json<AuthIdentityResponse> {
    Json(AuthIdentityResponse {
        actor,
        debug_bypass: auth.is_debug_bypass(),
    })
}

/// Inspect the currently authenticated admin/editor actor on the admin surface.
#[utoipa::path(
    get,
    path = "/auth/me",
    tag = "Admin / Auth",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Authorized admin-surface actor identity", body = AuthIdentityResponse),
        (status = 401, description = "Missing or invalid JWT", body = ErrorResponse),
        (status = 403, description = "Insufficient privileges for admin surface", body = ErrorResponse)
    )
)]
async fn admin_me(
    State(auth): State<AuthContext>,
    RequireAdminSurface(actor): RequireAdminSurface,
) -> Json<AuthIdentityResponse> {
    Json(AuthIdentityResponse {
        actor,
        debug_bypass: auth.is_debug_bypass(),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::debug::{DebugAuthConfig, HEADER_DEBUG_ROLES, HEADER_DEBUG_USER_ID};
    use crate::test_utils::{exp_in_future, sign_hs256};
    use crate::{JwtConfig, JwtTokenVerifier, require_admin_surface_middleware};

    const SECRET: &str = "auth-http-test-secret";

    async fn call(app: Router, req: Request<Body>) -> (StatusCode, Value) {
        let res = app.oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    #[tokio::test]
    async fn accepts_jwt_from_configured_cookie_on_front_and_admin() {
        let verifier = Arc::new(JwtTokenVerifier::new(JwtConfig::hs256(SECRET)).unwrap());
        let auth = AuthContext::with_cookie_names(verifier, vec!["session_jwt".into()]);

        let app = Router::new()
            .nest("/front", front_router(auth.clone()))
            .nest(
                "/admin",
                admin_router(auth.clone()).layer(axum::middleware::from_fn_with_state(
                    auth,
                    require_admin_surface_middleware,
                )),
            );

        let admin_jwt = sign_hs256(
            SECRET,
            &json!({ "sub": "adm-1", "is_admin": true, "exp": exp_in_future(3600) }),
        );
        let member_jwt = sign_hs256(
            SECRET,
            &json!({ "sub": "mem-1", "roles": ["member"], "exp": exp_in_future(3600) }),
        );

        let (status, body) = call(
            app.clone(),
            Request::builder()
                .uri("/front/auth/me")
                .header(header::COOKIE, format!("session_jwt={member_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["actor"]["user_id"], "mem-1");
        assert_eq!(body["debug_bypass"], false);

        // Regular member blocked by admin surface middleware -> 403
        let (status, _) = call(
            app.clone(),
            Request::builder()
                .uri("/admin/auth/me")
                .header(header::COOKIE, format!("session_jwt={member_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Admin via cookie -> 200
        let (status, body) = call(
            app,
            Request::builder()
                .uri("/admin/auth/me")
                .header(header::COOKIE, format!("session_jwt={admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["actor"]["is_admin"], true);
    }

    #[tokio::test]
    async fn debug_bypass_skips_cookie_and_jwt_and_supports_header_overrides() {
        let auth = AuthContext::debug_bypass(DebugAuthConfig::default());
        let app = Router::new()
            .nest("/front", front_router(auth.clone()))
            .nest(
                "/admin",
                admin_router(auth.clone()).layer(axum::middleware::from_fn_with_state(
                    auth,
                    require_admin_surface_middleware,
                )),
            );

        // Even with garbage cookie & malformed Authorization header, debug bypass skips checks
        let (status, body) = call(
            app.clone(),
            Request::builder()
                .uri("/admin/auth/me")
                .header(header::AUTHORIZATION, "Malformed garbage")
                .header(header::COOKIE, "access_token=not.a.jwt")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["debug_bypass"], true);
        assert_eq!(body["actor"]["user_id"], "debug-admin");
        assert_eq!(body["actor"]["is_admin"], true);

        // Overriding debug headers to regular member triggers 403 on admin surface
        let (status, _) = call(
            app,
            Request::builder()
                .uri("/admin/auth/me")
                .header(HEADER_DEBUG_USER_ID, "dev-member")
                .header(HEADER_DEBUG_ROLES, "member")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn admin_surface_middleware_caches_actor_without_double_jwt_verification() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use async_trait::async_trait;
        use cms_core::{CoreResult, ExternalUserId};

        struct CountingVerifier {
            calls: AtomicUsize,
        }

        #[async_trait]
        impl crate::TokenVerifier for CountingVerifier {
            async fn verify(&self, _token: &str) -> CoreResult<Actor> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(Actor {
                    user_id: ExternalUserId::new("adm-counted").unwrap(),
                    roles: vec!["admin".into()],
                    permissions: Vec::new(),
                    is_admin: true,
                    display_name: None,
                    email: None,
                })
            }
        }

        let verifier = Arc::new(CountingVerifier {
            calls: AtomicUsize::new(0),
        });
        let auth = AuthContext::new(verifier.clone());
        let app = admin_router(auth.clone()).layer(axum::middleware::from_fn_with_state(
            auth,
            require_admin_surface_middleware,
        ));

        let (status, body) = call(
            app,
            Request::builder()
                .uri("/auth/me")
                .header(header::AUTHORIZATION, "Bearer any-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["actor"]["user_id"], "adm-counted");
        assert_eq!(verifier.calls.load(Ordering::SeqCst), 1);
    }
}
