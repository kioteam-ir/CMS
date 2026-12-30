use axum::http::HeaderMap;
use cms_core::{Actor, CoreResult, ExternalUserId, Permission};

use crate::ClaimMapping;

pub const HEADER_DEBUG_USER_ID: &str = "x-debug-user-id";
pub const HEADER_DEBUG_ROLES: &str = "x-debug-roles";
pub const HEADER_DEBUG_IS_ADMIN: &str = "x-debug-is-admin";
pub const HEADER_DEBUG_PERMISSIONS: &str = "x-debug-permissions";
pub const HEADER_DEBUG_USER_NAME: &str = "x-debug-user-name";
pub const HEADER_DEBUG_ANONYMOUS: &str = "x-debug-anonymous";

/// Local-development configuration that bypasses cookie and JWT checks and
/// injects a synthetic `Actor`.
///
/// MUST remain disabled (`false`) outside local development.
#[derive(Debug, Clone)]
pub struct DebugAuthConfig {
    pub default_actor: Actor,
    pub admin_roles: Vec<String>,
    pub allow_header_override: bool,
}

impl Default for DebugAuthConfig {
    fn default() -> Self {
        let admin_roles = ClaimMapping::default().admin_roles;
        Self {
            default_actor: Actor {
                user_id: ExternalUserId::new("debug-admin")
                    .expect("static debug user id must be valid"),
                roles: vec!["admin".to_owned()],
                permissions: Vec::new(),
                is_admin: true,
                display_name: Some("Debug Admin".to_owned()),
                email: None,
            },
            admin_roles,
            allow_header_override: true,
        }
    }
}

impl DebugAuthConfig {
    /// Builds a synthetic actor for an incoming request without inspecting
    /// `Authorization` or `Cookie` headers.
    pub(crate) fn resolve_actor(&self, headers: &HeaderMap) -> CoreResult<Option<Actor>> {
        if self.allow_header_override
            && header_str(headers, HEADER_DEBUG_ANONYMOUS).is_some_and(parse_truthy)
        {
            return Ok(None);
        }

        let mut actor = self.default_actor.clone();
        if !self.allow_header_override {
            return Ok(Some(actor));
        }

        if let Some(raw_id) = header_str(headers, HEADER_DEBUG_USER_ID) {
            actor.user_id = ExternalUserId::new(raw_id)?;
        }

        if let Some(raw_roles) = header_str(headers, HEADER_DEBUG_ROLES) {
            let roles = split_csv(raw_roles);
            actor.is_admin = roles.iter().any(|r| {
                self.admin_roles
                    .iter()
                    .any(|admin_role| r.eq_ignore_ascii_case(admin_role))
            });
            actor.roles = roles;
        }

        if let Some(raw_is_admin) = header_str(headers, HEADER_DEBUG_IS_ADMIN) {
            actor.is_admin = parse_truthy(raw_is_admin);
        }

        if let Some(raw_perms) = header_str(headers, HEADER_DEBUG_PERMISSIONS) {
            actor.permissions = split_csv(raw_perms)
                .into_iter()
                .filter_map(|raw| Permission::from_claim_str(&raw))
                .collect();
        }

        if let Some(raw_name) = header_str(headers, HEADER_DEBUG_USER_NAME) {
            let trimmed = raw_name.trim();
            actor.display_name = (!trimmed.is_empty()).then(|| trimmed.to_owned());
        }

        Ok(Some(actor))
    }
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_truthy(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "yes"
    )
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn defaults_to_debug_admin_without_headers() {
        let cfg = DebugAuthConfig::default();
        let actor = cfg.resolve_actor(&HeaderMap::new()).unwrap().unwrap();
        assert_eq!(actor.user_id.as_str(), "debug-admin");
        assert!(actor.is_admin);
    }

    #[test]
    fn overrides_user_and_demotes_role_via_debug_headers() {
        let cfg = DebugAuthConfig::default();
        let mut headers = HeaderMap::new();
        headers.insert(HEADER_DEBUG_USER_ID, HeaderValue::from_static("reader-5"));
        headers.insert(HEADER_DEBUG_ROLES, HeaderValue::from_static("member"));
        headers.insert(
            HEADER_DEBUG_PERMISSIONS,
            HeaderValue::from_static("cms:posts:create"),
        );

        let actor = cfg.resolve_actor(&headers).unwrap().unwrap();
        assert_eq!(actor.user_id.as_str(), "reader-5");
        assert!(!actor.is_admin);
        assert!(actor.can(Permission::PostCreate));
    }

    #[test]
    fn supports_anonymous_simulation_in_debug_mode() {
        let cfg = DebugAuthConfig::default();
        let mut headers = HeaderMap::new();
        headers.insert(HEADER_DEBUG_ANONYMOUS, HeaderValue::from_static("true"));

        let actor = cfg.resolve_actor(&headers).unwrap();
        assert!(actor.is_none());
    }
}
