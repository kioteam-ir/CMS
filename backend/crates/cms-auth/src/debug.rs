use axum::http::HeaderMap;
use cms_core::{Actor, CoreError, CoreResult, ExternalUserId, Permission};

use crate::{ClaimMapping, has_admin_role};

pub const HEADER_DEBUG_USER_ID: &str = "x-debug-user-id";
pub const HEADER_DEBUG_ROLES: &str = "x-debug-roles";
pub const HEADER_DEBUG_IS_ADMIN: &str = "x-debug-is-admin";
pub const HEADER_DEBUG_PERMISSIONS: &str = "x-debug-permissions";
pub const HEADER_DEBUG_USER_NAME: &str = "x-debug-user-name";
pub const HEADER_DEBUG_ANONYMOUS: &str = "x-debug-anonymous";

/// Single source of truth for all dev-only debug override headers (used by CORS).
pub const ALL_DEBUG_HEADERS: [&str; 6] = [
    HEADER_DEBUG_USER_ID,
    HEADER_DEBUG_ROLES,
    HEADER_DEBUG_IS_ADMIN,
    HEADER_DEBUG_PERMISSIONS,
    HEADER_DEBUG_USER_NAME,
    HEADER_DEBUG_ANONYMOUS,
];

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
            && let Some(raw_anon) = header_raw(headers, HEADER_DEBUG_ANONYMOUS)?
            && parse_bool_strict(HEADER_DEBUG_ANONYMOUS, raw_anon)?
        {
            return Ok(None);
        }

        let mut actor = self.default_actor.clone();
        if !self.allow_header_override {
            return Ok(Some(actor));
        }

        if let Some(raw_id) = header_non_empty(headers, HEADER_DEBUG_USER_ID)? {
            actor.user_id = ExternalUserId::new(raw_id)?;
        }

        let roles_overridden = if let Some(raw_roles) = header_raw(headers, HEADER_DEBUG_ROLES)? {
            let roles = split_csv(raw_roles);
            actor.is_admin = has_admin_role(&roles, &self.admin_roles);
            actor.roles = roles;
            true
        } else {
            false
        };

        if let Some(raw_is_admin) = header_non_empty(headers, HEADER_DEBUG_IS_ADMIN)? {
            actor.is_admin = parse_bool_strict(HEADER_DEBUG_IS_ADMIN, raw_is_admin)?;
        }

        if let Some(raw_perms) = header_raw(headers, HEADER_DEBUG_PERMISSIONS)? {
            actor.permissions = split_csv(raw_perms)
                .into_iter()
                .filter_map(|raw| Permission::from_claim_str(&raw))
                .collect();
        } else if roles_overridden && !actor.is_admin {
            // Avoid leaking env-configured permissions when explicitly demoting role via header.
            actor.permissions.clear();
        }

        if let Some(raw_name) = header_raw(headers, HEADER_DEBUG_USER_NAME)? {
            let trimmed = raw_name.trim();
            actor.display_name = (!trimmed.is_empty()).then(|| trimmed.to_owned());
        }

        Ok(Some(actor))
    }
}

fn header_raw<'a>(headers: &'a HeaderMap, name: &str) -> CoreResult<Option<&'a str>> {
    let Some(value) = headers.get(name) else {
        return Ok(None);
    };
    let s = value
        .to_str()
        .map_err(|_| CoreError::Validation(format!("invalid UTF-8 in debug header '{name}'")))?;
    Ok(Some(s.trim()))
}

fn header_non_empty<'a>(headers: &'a HeaderMap, name: &str) -> CoreResult<Option<&'a str>> {
    Ok(header_raw(headers, name)?.filter(|s| !s.is_empty()))
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_bool_strict(header_name: &str, raw: &str) -> CoreResult<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        other => Err(CoreError::Validation(format!(
            "invalid boolean value '{other}' for debug header '{header_name}'"
        ))),
    }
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
    fn overrides_user_and_demotes_role_clearing_inherited_env_permissions() {
        let mut cfg = DebugAuthConfig::default();
        cfg.default_actor.permissions = vec![Permission::PostCreate];

        let mut headers = HeaderMap::new();
        headers.insert(HEADER_DEBUG_USER_ID, HeaderValue::from_static("reader-5"));
        headers.insert(HEADER_DEBUG_ROLES, HeaderValue::from_static("member"));

        let actor = cfg.resolve_actor(&headers).unwrap().unwrap();
        assert_eq!(actor.user_id.as_str(), "reader-5");
        assert!(!actor.is_admin);
        assert!(actor.permissions.is_empty());
        assert!(!actor.has_admin_surface_access());
    }

    #[test]
    fn rejects_invalid_boolean_override_instead_of_silently_coercing() {
        let cfg = DebugAuthConfig::default();
        let mut headers = HeaderMap::new();
        headers.insert(HEADER_DEBUG_IS_ADMIN, HeaderValue::from_static("maybe"));

        assert!(cfg.resolve_actor(&headers).is_err());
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
