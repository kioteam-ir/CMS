pub mod config;
pub mod extractors;
pub mod policy;
pub mod verifier;

#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils;

pub use config::{ClaimMapping, JwtAlgorithm, JwtConfig, JwtKeyMaterial};
pub use extractors::{AuthContext, AuthenticatedUser, OptionalUser, RequireAdmin};
pub use policy::{require_admin, require_owner_or_permission, require_permission};
pub use verifier::{JwtTokenVerifier, TokenVerifier};
