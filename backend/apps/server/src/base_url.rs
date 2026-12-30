use cms_core::{CoreError, CoreResult};

/// Host-configured root address and optional mount path prefix (`CMS_BASE_URL`).
///
/// Supports either a full host URL (`https://example.com`, `https://example.com/api`)
/// or a path-only prefix (`/api`, `""`), producing clean `blog/front` and `blog/admin`
/// mount paths without duplicate slashes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BaseUrl {
    origin: Option<String>,
    mount_prefix: String,
}

impl BaseUrl {
    pub fn parse(raw: &str) -> CoreResult<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "/" {
            return Ok(Self::default());
        }

        if trimmed.chars().any(char::is_whitespace) {
            return Err(CoreError::Validation(
                "CMS_BASE_URL must not contain whitespace".into(),
            ));
        }

        if trimmed.contains('?') || trimmed.contains('#') {
            return Err(CoreError::Validation(
                "CMS_BASE_URL must not contain query parameters or fragments".into(),
            ));
        }

        if let Some((scheme, rest)) = trimmed.split_once("://") {
            let scheme_lower = scheme.to_ascii_lowercase();
            if scheme_lower != "http" && scheme_lower != "https" {
                return Err(CoreError::Validation(format!(
                    "CMS_BASE_URL only supports http and https schemes, got '{scheme}'"
                )));
            }

            let (authority, path_part) = match rest.split_once('/') {
                Some((auth, path)) => (auth, path),
                None => (rest, ""),
            };

            if authority.is_empty() {
                return Err(CoreError::Validation(
                    "CMS_BASE_URL is missing host authority after scheme".into(),
                ));
            }
            if authority.contains('@') {
                return Err(CoreError::Validation(
                    "CMS_BASE_URL must not contain embedded userinfo credentials".into(),
                ));
            }

            let mount_prefix = normalize_mount_path(path_part)?;
            let normalized_authority = authority.to_ascii_lowercase();
            Ok(Self {
                origin: Some(format!("{scheme_lower}://{normalized_authority}")),
                mount_prefix,
            })
        } else {
            let mount_prefix = normalize_mount_path(trimmed)?;
            Ok(Self {
                origin: None,
                mount_prefix,
            })
        }
    }

    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    pub fn mount_prefix(&self) -> &str {
        &self.mount_prefix
    }

    /// Relative mount path for the admin surface (`.../blog/admin`).
    pub fn admin_prefix(&self) -> String {
        format!("{}/blog/admin", self.mount_prefix)
    }

    /// Relative mount path for the front surface (`.../blog/front`).
    pub fn front_prefix(&self) -> String {
        format!("{}/blog/front", self.mount_prefix)
    }

    /// Relative mount path for Swagger UI (`.../blog/docs`).
    pub fn docs_path(&self) -> String {
        format!("{}/blog/docs", self.mount_prefix)
    }

    /// Relative mount path for the raw OpenAPI 3 JSON schema (`.../blog/docs/openapi.json`).
    pub fn openapi_json_path(&self) -> String {
        format!("{}/blog/docs/openapi.json", self.mount_prefix)
    }
}

fn normalize_mount_path(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    let mut segments = Vec::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            return Err(CoreError::Validation(
                "CMS_BASE_URL path must not contain empty segments ('//')".into(),
            ));
        }
        if segment == "." || segment == ".." {
            return Err(CoreError::Validation(
                "CMS_BASE_URL path must not contain dot segments".into(),
            ));
        }
        if segment.contains(['{', '}', '*']) {
            return Err(CoreError::Validation(
                "CMS_BASE_URL path must not contain router wildcard characters ('{', '}', '*')"
                    .into(),
            ));
        }
        segments.push(segment);
    }

    Ok(format!("/{}", segments.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_root_base_url_mounts_at_blog_root() {
        for raw in ["", "   ", "/"] {
            let base = BaseUrl::parse(raw).unwrap();
            assert_eq!(base.origin(), None);
            assert_eq!(base.mount_prefix(), "");
            assert_eq!(base.admin_prefix(), "/blog/admin");
            assert_eq!(base.front_prefix(), "/blog/front");
        }
    }

    #[test]
    fn parses_full_host_url_lowercasing_origin_for_cors_matching() {
        let host_only = BaseUrl::parse("https://Example.COM/").unwrap();
        assert_eq!(host_only.origin(), Some("https://example.com"));
        assert_eq!(host_only.mount_prefix(), "");
        assert_eq!(host_only.admin_prefix(), "/blog/admin");
        assert_eq!(host_only.front_prefix(), "/blog/front");

        let with_prefix = BaseUrl::parse("HTTPS://Shop.Example.com:8443/api/v1/").unwrap();
        assert_eq!(with_prefix.origin(), Some("https://shop.example.com:8443"));
        assert_eq!(with_prefix.mount_prefix(), "/api/v1");
        assert_eq!(with_prefix.admin_prefix(), "/api/v1/blog/admin");
        assert_eq!(with_prefix.front_prefix(), "/api/v1/blog/front");
    }

    #[test]
    fn parses_path_only_prefix() {
        let base = BaseUrl::parse("api/cms/").unwrap();
        assert_eq!(base.origin(), None);
        assert_eq!(base.mount_prefix(), "/api/cms");
        assert_eq!(base.admin_prefix(), "/api/cms/blog/admin");
        assert_eq!(base.front_prefix(), "/api/cms/blog/front");
    }

    #[test]
    fn rejects_invalid_base_urls_userinfo_and_router_wildcards() {
        assert!(BaseUrl::parse("ftp://example.com").is_err());
        assert!(BaseUrl::parse("https://").is_err());
        assert!(BaseUrl::parse("https://user:pass@example.com").is_err());
        assert!(BaseUrl::parse("https://example.com?debug=1").is_err());
        assert!(BaseUrl::parse("/api/../secret").is_err());
        assert!(BaseUrl::parse("/api//v1").is_err());
        assert!(BaseUrl::parse("/api/{tenant}").is_err());
        assert!(BaseUrl::parse("/api/*").is_err());
    }
}
