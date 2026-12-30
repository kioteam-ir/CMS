use cms_core::{CoreError, CoreResult};
use jsonwebtoken::Algorithm;

/// Supported JWT signature algorithms for host-issued tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JwtAlgorithm {
    Hs256,
    Hs384,
    Hs512,
    Rs256,
    Es256,
}

impl JwtAlgorithm {
    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "HS256" => Ok(Self::Hs256),
            "HS384" => Ok(Self::Hs384),
            "HS512" => Ok(Self::Hs512),
            "RS256" => Ok(Self::Rs256),
            "ES256" => Ok(Self::Es256),
            other => Err(CoreError::Validation(format!(
                "unsupported JWT algorithm: {other}"
            ))),
        }
    }

    pub fn is_symmetric(self) -> bool {
        matches!(self, Self::Hs256 | Self::Hs384 | Self::Hs512)
    }

    pub(crate) fn to_jsonwebtoken(self) -> Algorithm {
        match self {
            Self::Hs256 => Algorithm::HS256,
            Self::Hs384 => Algorithm::HS384,
            Self::Hs512 => Algorithm::HS512,
            Self::Rs256 => Algorithm::RS256,
            Self::Es256 => Algorithm::ES256,
        }
    }
}

/// Key material used to verify host-application JWT signatures.
#[derive(Clone)]
pub enum JwtKeyMaterial {
    HmacSecret(String),
    PublicKeyPem(String),
}

impl std::fmt::Debug for JwtKeyMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HmacSecret(_) => f.write_str("JwtKeyMaterial::HmacSecret([REDACTED])"),
            Self::PublicKeyPem(_) => f.write_str("JwtKeyMaterial::PublicKeyPem([REDACTED])"),
        }
    }
}

/// Maps custom JWT claim names from any host application into CMS identity fields.
#[derive(Debug, Clone)]
pub struct ClaimMapping {
    pub user_id_claim: String,
    pub roles_claim: String,
    pub permissions_claim: String,
    pub is_admin_claim: Option<String>,
    pub display_name_claim: Option<String>,
    pub email_claim: Option<String>,
    pub admin_roles: Vec<String>,
    /// Coarse permission claim strings that confer full CMS administrator status.
    pub admin_permissions: Vec<String>,
}

impl Default for ClaimMapping {
    fn default() -> Self {
        Self {
            user_id_claim: "sub".to_owned(),
            roles_claim: "roles".to_owned(),
            permissions_claim: "permissions".to_owned(),
            is_admin_claim: Some("is_admin".to_owned()),
            display_name_claim: Some("name".to_owned()),
            email_claim: Some("email".to_owned()),
            admin_roles: vec![
                "admin".to_owned(),
                "super_admin".to_owned(),
                "cms_admin".to_owned(),
            ],
            admin_permissions: vec![
                "cms:admin".to_owned(),
                "admin".to_owned(),
                "cms:*".to_owned(),
                "*".to_owned(),
            ],
        }
    }
}

/// Checks case-insensitively whether any actor role matches configured admin roles.
pub fn has_admin_role(roles: &[String], admin_roles: &[String]) -> bool {
    roles.iter().any(|role| {
        admin_roles
            .iter()
            .any(|admin_role| role.eq_ignore_ascii_case(admin_role))
    })
}

/// Configuration for verifying JWT tokens minted by the host website.
#[derive(Debug, Clone)]
pub struct JwtConfig {
    pub algorithm: JwtAlgorithm,
    pub key: JwtKeyMaterial,
    pub issuer: Option<String>,
    pub audience: Option<String>,
    pub leeway_secs: u64,
    /// Cookie names checked (in priority order) when no `Authorization: Bearer` header is sent.
    pub cookie_names: Vec<String>,
    pub claims: ClaimMapping,
}

impl JwtConfig {
    pub fn hs256(secret: impl Into<String>) -> Self {
        Self {
            algorithm: JwtAlgorithm::Hs256,
            key: JwtKeyMaterial::HmacSecret(secret.into()),
            issuer: None,
            audience: None,
            leeway_secs: 60,
            cookie_names: default_cookie_names(),
            claims: ClaimMapping::default(),
        }
    }
}

pub fn default_cookie_names() -> Vec<String> {
    vec!["access_token".to_owned()]
}
