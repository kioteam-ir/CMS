pub mod config;
pub mod debug;
pub mod extractors;
pub mod http;
pub mod policy;
mod token;
pub mod verifier;

#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils;

pub use config::{
    ClaimMapping, JwtAlgorithm, JwtConfig, JwtKeyMaterial, default_cookie_names, has_admin_role,
};
pub use debug::{ALL_DEBUG_HEADERS, DebugAuthConfig};
pub use extractors::{
    AuthContext, AuthenticatedUser, OptionalUser, RequireAdmin, RequireAdminSurface,
    require_admin_surface_middleware,
};
pub use http::{
    AdminAuthApiDoc, AuthIdentityResponse, FrontAuthApiDoc, SECURITY_BEARER, SECURITY_COOKIE,
    admin_router, front_router,
};
pub use policy::{
    require_admin, require_admin_surface, require_owner_or_permission, require_permission,
};
pub use verifier::{JwtTokenVerifier, TokenVerifier};
