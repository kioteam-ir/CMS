use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::http::{HeaderName, HeaderValue, Method, header};
use cms_auth::{
    ALL_DEBUG_HEADERS, AuthContext, JwtTokenVerifier, TokenVerifier,
    require_admin_surface_middleware,
};
use cms_authors::{AuthorService, InMemoryAuthorRepository};
use cms_blog::{BlogService, InMemoryPostRepository};
use cms_core::{AuthorLookup, CoreError, CoreResult, ModuleInfo, PostId};
use cms_db::{DatabaseEngine, DatabaseHandle, InMemoryDatabase};
use cms_engagement::{
    EngagementService, InMemoryCommentRepository, InMemoryLikeRepository, PostExistenceChecker,
};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::{AuthConfig, BaseUrl, ServerConfig, health, openapi};

/// Registry of all feature modules composed into the CMS backend.
pub fn registered_modules() -> Vec<ModuleInfo> {
    vec![
        cms_authors::MODULE_INFO,
        cms_blog::MODULE_INFO,
        cms_engagement::MODULE_INFO,
    ]
}

/// Assembled module services and infrastructure handles passed to router wiring.
pub struct AppModules {
    pub db: Arc<dyn DatabaseHandle>,
    pub auth: AuthContext,
    pub authors: Arc<AuthorService>,
    pub blog: Arc<BlogService>,
    pub engagement: Arc<EngagementService>,
}

/// Composition-root bridge allowing `cms-engagement` to check post existence
/// without creating a crate dependency on `cms-blog`.
struct BlogPostExistenceBridge {
    blog: Arc<BlogService>,
}

#[async_trait]
impl PostExistenceChecker for BlogPostExistenceBridge {
    async fn post_exists(&self, post_id: PostId) -> CoreResult<bool> {
        self.blog.is_published(post_id).await
    }
}

impl AppModules {
    /// Wires all CMS modules with in-memory repositories and the given auth context.
    ///
    /// When a concrete SQL driver adapter (PostgreSQL / MySQL / SQLite) is added
    /// in `cms-db`, a sibling constructor wires the SQL repository implementations
    /// while leaving every domain module and HTTP handler untouched.
    pub fn in_memory(db: Arc<dyn DatabaseHandle>, auth: AuthContext) -> Self {
        let author_repo = Arc::new(InMemoryAuthorRepository::new());
        let authors = Arc::new(AuthorService::new(author_repo));
        let author_lookup: Arc<dyn AuthorLookup> = authors.clone();

        let post_repo = Arc::new(InMemoryPostRepository::new());
        let blog = Arc::new(BlogService::new(post_repo, author_lookup.clone()));

        let post_checker: Arc<dyn PostExistenceChecker> =
            Arc::new(BlogPostExistenceBridge { blog: blog.clone() });
        let comment_repo = Arc::new(InMemoryCommentRepository::new());
        let like_repo = Arc::new(InMemoryLikeRepository::new());
        let engagement = Arc::new(EngagementService::new(
            post_checker,
            comment_repo,
            like_repo,
            author_lookup,
        ));

        Self {
            db,
            auth,
            authors,
            blog,
            engagement,
        }
    }
}

/// HTTP mounting options controlling Base URL, CORS, and Swagger UI exposure.
#[derive(Debug, Clone)]
pub struct RouterOptions {
    pub base_url: BaseUrl,
    pub cors_origins: Vec<String>,
    pub docs_enabled: bool,
}

impl RouterOptions {
    pub fn new(base_url: BaseUrl) -> Self {
        Self {
            base_url,
            cors_origins: vec!["*".to_owned()],
            docs_enabled: true,
        }
    }
}

/// Builds the full HTTP application router from environment configuration.
pub fn build_router_from_config(config: &ServerConfig) -> CoreResult<Router> {
    let db: Arc<dyn DatabaseHandle> = match config.database.engine {
        DatabaseEngine::InMemory => Arc::new(InMemoryDatabase::from_config(&config.database)?),
        engine @ (DatabaseEngine::Postgres | DatabaseEngine::MySql | DatabaseEngine::Sqlite) => {
            return Err(CoreError::Storage(format!(
                "database engine '{engine:?}' adapter is not wired yet; plug its SQL repository adapters into cms-server"
            )));
        }
    };

    let auth = match &config.auth {
        AuthConfig::Jwt(jwt_cfg) => {
            let verifier: Arc<dyn TokenVerifier> =
                Arc::new(JwtTokenVerifier::new(jwt_cfg.clone())?);
            AuthContext::with_cookie_names(verifier, jwt_cfg.cookie_names.clone())
        }
        AuthConfig::DebugBypass(debug_cfg) => AuthContext::debug_bypass(debug_cfg.clone()),
    };
    let modules = AppModules::in_memory(db, auth);

    build_router(
        modules,
        &RouterOptions {
            base_url: config.base_url.clone(),
            cors_origins: config.cors_origins.clone(),
            docs_enabled: config.docs_enabled,
        },
    )
}

/// Mounts all module routers across the `blog/front` and `blog/admin` surfaces
/// under the host-configured `BaseUrl`, attaching the admin surface auth guard,
/// optional Swagger UI, health probes, CORS, and request tracing.
pub fn build_router(modules: AppModules, options: &RouterOptions) -> CoreResult<Router> {
    let debug_bypass = modules.auth.is_debug_bypass();

    let front_surface = Router::new()
        .merge(cms_auth::front_router(modules.auth.clone()))
        .merge(cms_authors::front_router(
            modules.authors.clone(),
            modules.auth.clone(),
        ))
        .merge(cms_blog::front_router(modules.blog.clone()))
        .merge(cms_engagement::front_router(
            modules.engagement.clone(),
            modules.auth.clone(),
        ));

    let admin_surface = Router::new()
        .merge(cms_auth::admin_router(modules.auth.clone()))
        .merge(cms_authors::admin_router(
            modules.authors,
            modules.auth.clone(),
        ))
        .merge(cms_blog::admin_router(modules.blog, modules.auth.clone()))
        .merge(cms_engagement::admin_router(
            modules.engagement,
            modules.auth.clone(),
        ))
        .layer(axum::middleware::from_fn_with_state(
            modules.auth.clone(),
            require_admin_surface_middleware,
        ));

    let mut root = Router::new()
        .merge(health::router(modules.db))
        .nest(&options.base_url.front_prefix(), front_surface)
        .nest(&options.base_url.admin_prefix(), admin_surface);

    if options.docs_enabled {
        root = root.merge(openapi::swagger_ui_router(&options.base_url, &modules.auth));
    }

    let cors = build_cors_layer(&options.cors_origins, debug_bypass)?;
    Ok(root.layer(cors).layer(TraceLayer::new_for_http()))
}

fn build_cors_layer(origins: &[String], debug_bypass: bool) -> CoreResult<CorsLayer> {
    if origins.is_empty() || origins.iter().any(|o| o == "*") {
        return Ok(CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any));
    }

    let parsed: Vec<HeaderValue> = origins
        .iter()
        .map(|origin| {
            HeaderValue::from_str(origin).map_err(|err| {
                CoreError::Validation(format!("invalid CORS origin '{origin}': {err}"))
            })
        })
        .collect::<CoreResult<Vec<_>>>()?;

    let mut allowed_headers = vec![header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT];
    if debug_bypass {
        for debug_header in ALL_DEBUG_HEADERS {
            allowed_headers.push(HeaderName::from_static(debug_header));
        }
    }

    Ok(CorsLayer::new()
        .allow_origin(AllowOrigin::list(parsed))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(allowed_headers))
}
