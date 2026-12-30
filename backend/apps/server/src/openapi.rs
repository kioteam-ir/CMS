use cms_auth::{
    ALL_DEBUG_HEADERS, AdminAuthApiDoc, AuthContext, FrontAuthApiDoc, SECURITY_BEARER,
    SECURITY_COOKIE, default_cookie_names,
};
use cms_authors::{AdminAuthorsApiDoc, FrontAuthorsApiDoc};
use cms_blog::{AdminBlogApiDoc, FrontBlogApiDoc};
use cms_core::{
    Actor, AuthorSummary, CommentId, ErrorBody, ErrorResponse, ExternalUserId, Permission, PostId,
};
use cms_engagement::{AdminEngagementApiDoc, FrontEngagementApiDoc};
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa_swagger_ui::SwaggerUi;

use crate::BaseUrl;
use crate::health::HealthApiDoc;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Standalone Embeddable CMS API",
        version = env!("CARGO_PKG_VERSION"),
        description = "Modular Rust CMS service mounted under the host application's Base URL with separated `blog/front` and `blog/admin` route surfaces."
    ),
    components(schemas(
        ExternalUserId,
        PostId,
        CommentId,
        Permission,
        Actor,
        AuthorSummary,
        ErrorResponse,
        ErrorBody
    )),
    tags(
        (name = "Front / Auth", description = "Caller identity inspection on the front surface"),
        (name = "Front / Posts", description = "Public published blog posts"),
        (name = "Front / Authors", description = "Public author profiles and self-profile updates"),
        (name = "Front / Comments", description = "Post comments for readers and members"),
        (name = "Front / Likes", description = "Post likes for readers and members"),
        (name = "Admin / Auth", description = "Admin-surface identity inspection"),
        (name = "Admin / Posts", description = "Admin/editor post CRUD and publishing"),
        (name = "Admin / Authors", description = "Admin author profile management"),
        (name = "Admin / Comments", description = "Admin/moderator comment moderation"),
        (name = "System / Health", description = "Docker and orchestrator liveness/readiness probes")
    )
)]
struct BaseApiDoc;

/// Composes the full OpenAPI 3 document from every isolated module crate using
/// the active host `BaseUrl` prefixes and authentication security schemes.
pub fn build_openapi_doc(base_url: &BaseUrl, auth: &AuthContext) -> utoipa::openapi::OpenApi {
    let mut front_doc = FrontAuthApiDoc::openapi();
    front_doc.merge(FrontAuthorsApiDoc::openapi());
    front_doc.merge(FrontBlogApiDoc::openapi());
    front_doc.merge(FrontEngagementApiDoc::openapi());

    let mut admin_doc = AdminAuthApiDoc::openapi();
    admin_doc.merge(AdminAuthorsApiDoc::openapi());
    admin_doc.merge(AdminBlogApiDoc::openapi());
    admin_doc.merge(AdminEngagementApiDoc::openapi());

    let mut doc = BaseApiDoc::openapi();
    doc.merge(HealthApiDoc::openapi());
    doc = doc
        .nest(base_url.front_prefix(), front_doc)
        .nest(base_url.admin_prefix(), admin_doc);

    let primary_cookie = auth
        .cookie_names()
        .first()
        .cloned()
        .or_else(|| default_cookie_names().into_iter().next())
        .unwrap_or_else(|| "access_token".to_owned());

    let components = doc.components.get_or_insert_with(Default::default);
    components.add_security_scheme(
        SECURITY_BEARER,
        SecurityScheme::Http(
            HttpBuilder::new()
                .scheme(HttpAuthScheme::Bearer)
                .bearer_format("JWT")
                .description(Some(
                    "Host-issued JWT passed in the `Authorization: Bearer <token>` header.",
                ))
                .build(),
        ),
    );
    components.add_security_scheme(
        SECURITY_COOKIE,
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
            primary_cookie.clone(),
            format!("Host-issued JWT stored in the `{primary_cookie}` HTTP cookie."),
        ))),
    );

    if auth.is_debug_bypass() {
        let headers = ALL_DEBUG_HEADERS.join("`, `");
        let banner = format!(
            "\n\n> **WARNING: `CMS_DEBUG_SKIP_AUTH=true` is active.** Cookie and JWT verification are bypassed. Optional dev override headers: `{headers}`."
        );
        doc.info
            .description
            .get_or_insert_with(String::new)
            .push_str(&banner);
    }

    doc
}

/// Builds the Swagger UI router mounted at `{base_url}/blog/docs` serving the
/// OpenAPI 3 JSON schema at `{base_url}/blog/docs/openapi.json`.
pub fn swagger_ui_router(base_url: &BaseUrl, auth: &AuthContext) -> SwaggerUi {
    let doc = build_openapi_doc(base_url, auth);
    SwaggerUi::new(base_url.docs_path()).url(base_url.openapi_json_path(), doc)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use cms_auth::DebugAuthConfig;
    use serde_json::Value;

    use super::*;

    fn collect_refs(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(r)) = map.get("$ref") {
                    out.insert(r.clone());
                }
                for v in map.values() {
                    collect_refs(v, out);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect_refs(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn all_openapi_schema_refs_resolve_in_components() {
        let auth = AuthContext::debug_bypass(DebugAuthConfig::default());
        let doc = build_openapi_doc(&BaseUrl::parse("/api").unwrap(), &auth);
        let json = serde_json::to_value(&doc).unwrap();

        let schemas = json["components"]["schemas"].as_object().unwrap();
        let mut refs = BTreeSet::new();
        collect_refs(&json, &mut refs);

        assert!(!refs.is_empty(), "expected OpenAPI spec to contain $refs");

        let mut dangling = Vec::new();
        for reference in refs {
            if let Some(name) = reference.strip_prefix("#/components/schemas/")
                && !schemas.contains_key(name)
            {
                dangling.push(reference);
            }
        }

        assert!(
            dangling.is_empty(),
            "dangling OpenAPI $ref schemas (broken in Swagger UI): {dangling:?}"
        );
    }
}
