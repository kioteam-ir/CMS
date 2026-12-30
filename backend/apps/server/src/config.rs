use std::env;
use std::net::SocketAddr;

use cms_auth::{
    ClaimMapping, DebugAuthConfig, JwtAlgorithm, JwtConfig, JwtKeyMaterial, default_cookie_names,
    has_admin_role,
};
use cms_core::{Actor, CoreError, CoreResult, ExternalUserId, Permission};
use cms_db::{DatabaseConfig, DatabaseEngine, PoolConfig, StorageNamespace};

use crate::BaseUrl;

/// Active authentication strategy loaded from environment configuration.
#[derive(Debug, Clone)]
pub enum AuthConfig {
    Jwt(JwtConfig),
    DebugBypass(DebugAuthConfig),
}

impl AuthConfig {
    pub fn is_debug_bypass(&self) -> bool {
        matches!(self, Self::DebugBypass(_))
    }
}

/// 12-factor environment configuration designed for embedding the CMS container
/// directly inside any host application's Docker setup.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub base_url: BaseUrl,
    pub cors_origins: Vec<String>,
    pub docs_enabled: bool,
    pub database: DatabaseConfig,
    pub auth: AuthConfig,
}

impl ServerConfig {
    pub fn from_env() -> CoreResult<Self> {
        let bind_raw = env_or("CMS_BIND_ADDR", "0.0.0.0:8080");
        let bind_addr: SocketAddr = bind_raw.parse().map_err(|err| {
            CoreError::Validation(format!("invalid CMS_BIND_ADDR '{bind_raw}': {err}"))
        })?;

        let base_url = BaseUrl::parse(&env_or("CMS_BASE_URL", ""))?;

        let cors_origins = match env_opt("CMS_CORS_ORIGINS") {
            Some(raw) => parse_csv(&raw),
            None => match base_url.origin() {
                Some(origin) => vec![origin.to_owned()],
                None => vec!["*".to_owned()],
            },
        };

        let docs_enabled = parse_bool_env("CMS_DOCS_ENABLED", true)?;
        let database = load_database_config()?;
        let auth = load_auth_config()?;

        Ok(Self {
            bind_addr,
            base_url,
            cors_origins,
            docs_enabled,
            database,
            auth,
        })
    }
}

fn load_database_config() -> CoreResult<DatabaseConfig> {
    let url = env_or("DATABASE_URL", "memory://local");
    let engine = match env_opt("CMS_DB_ENGINE") {
        Some(raw) => DatabaseEngine::parse_override(&raw)?,
        None => DatabaseEngine::from_url(&url)?,
    };

    let namespace = StorageNamespace {
        schema: env_opt("CMS_DB_SCHEMA"),
        table_prefix: env_or("CMS_DB_TABLE_PREFIX", "cms_"),
        migrations_table: env_or("CMS_DB_MIGRATIONS_TABLE", "_cms_schema_migrations"),
    };

    let pool = PoolConfig {
        max_connections: parse_u32_env("CMS_DB_MAX_CONNECTIONS", 5)?,
        min_connections: parse_u32_env("CMS_DB_MIN_CONNECTIONS", 1)?,
        connect_timeout_secs: parse_u64_env("CMS_DB_CONNECT_TIMEOUT_SECS", 5)?,
    };

    let auto_migrate = parse_bool_env("CMS_DB_AUTO_MIGRATE", true)?;

    let config = DatabaseConfig {
        url,
        engine,
        namespace,
        pool,
        auto_migrate,
    };
    config.validate()?;
    Ok(config)
}

fn load_auth_config() -> CoreResult<AuthConfig> {
    let default_claims = ClaimMapping::default();
    let admin_roles = match env_opt("CMS_JWT_ADMIN_ROLES") {
        Some(raw) => parse_csv(&raw),
        None => default_claims.admin_roles.clone(),
    };

    if parse_bool_env("CMS_DEBUG_SKIP_AUTH", false)? {
        let user_id = ExternalUserId::new(env_or("CMS_DEBUG_USER_ID", "debug-admin"))?;
        let roles_from_env = env_opt("CMS_DEBUG_USER_ROLES").map(|raw| parse_csv(&raw));
        let roles = match &roles_from_env {
            Some(configured) => configured.clone(),
            None => vec![
                admin_roles
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "admin".to_owned()),
            ],
        };
        let permissions = env_opt("CMS_DEBUG_USER_PERMISSIONS")
            .map(|raw| {
                parse_csv(&raw)
                    .into_iter()
                    .filter_map(|p| Permission::from_claim_str(&p))
                    .collect()
            })
            .unwrap_or_default();

        let is_admin = match env_opt("CMS_DEBUG_IS_ADMIN") {
            Some(_) => parse_bool_env("CMS_DEBUG_IS_ADMIN", true)?,
            None if roles_from_env.is_none() => true,
            None => has_admin_role(&roles, &admin_roles),
        };

        let display_name = Some(env_or("CMS_DEBUG_USER_NAME", "Debug Admin"));
        let allow_header_override = parse_bool_env("CMS_DEBUG_ALLOW_HEADER_OVERRIDE", true)?;

        return Ok(AuthConfig::DebugBypass(DebugAuthConfig {
            default_actor: Actor {
                user_id,
                roles,
                permissions,
                is_admin,
                display_name,
                email: None,
            },
            admin_roles,
            allow_header_override,
        }));
    }

    let algorithm = JwtAlgorithm::parse(&env_or("CMS_JWT_ALGORITHM", "HS256"))?;
    let key = if algorithm.is_symmetric() {
        let secret = env_opt("CMS_JWT_SECRET").ok_or_else(|| {
            CoreError::Validation(
                "CMS_JWT_SECRET is required when using symmetric HS* JWT algorithms (or enable CMS_DEBUG_SKIP_AUTH=true for local dev)".into(),
            )
        })?;
        JwtKeyMaterial::HmacSecret(secret)
    } else {
        let pem = env_opt("CMS_JWT_PUBLIC_KEY_PEM").ok_or_else(|| {
            CoreError::Validation(
                "CMS_JWT_PUBLIC_KEY_PEM is required when using asymmetric RS256/ES256 algorithms"
                    .into(),
            )
        })?;
        JwtKeyMaterial::PublicKeyPem(pem.replace("\\n", "\n"))
    };

    let admin_permissions = match env_opt("CMS_JWT_ADMIN_PERMISSIONS") {
        Some(raw) => parse_csv(&raw),
        None => default_claims.admin_permissions,
    };

    let claims = ClaimMapping {
        user_id_claim: env_or("CMS_JWT_USER_ID_CLAIM", &default_claims.user_id_claim),
        roles_claim: env_or("CMS_JWT_ROLES_CLAIM", &default_claims.roles_claim),
        permissions_claim: env_or(
            "CMS_JWT_PERMISSIONS_CLAIM",
            &default_claims.permissions_claim,
        ),
        is_admin_claim: env_opt("CMS_JWT_IS_ADMIN_CLAIM").or(default_claims.is_admin_claim),
        display_name_claim: env_opt("CMS_JWT_DISPLAY_NAME_CLAIM")
            .or(default_claims.display_name_claim),
        email_claim: env_opt("CMS_JWT_EMAIL_CLAIM").or(default_claims.email_claim),
        admin_roles,
        admin_permissions,
    };

    let cookie_names = env_opt("CMS_JWT_COOKIE_NAME")
        .map(|raw| parse_csv(&raw))
        .unwrap_or_else(default_cookie_names);

    Ok(AuthConfig::Jwt(JwtConfig {
        algorithm,
        key,
        issuer: env_opt("CMS_JWT_ISSUER"),
        audience: env_opt("CMS_JWT_AUDIENCE"),
        leeway_secs: parse_u64_env("CMS_JWT_LEEWAY_SECS", 60)?,
        cookie_names,
        claims,
    }))
}

fn env_opt(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn env_or(key: &str, default: &str) -> String {
    env_opt(key).unwrap_or_else(|| default.to_owned())
}

fn parse_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_u32_env(key: &str, default: u32) -> CoreResult<u32> {
    match env_opt(key) {
        Some(raw) => raw
            .parse::<u32>()
            .map_err(|err| CoreError::Validation(format!("invalid {key} '{raw}': {err}"))),
        None => Ok(default),
    }
}

fn parse_u64_env(key: &str, default: u64) -> CoreResult<u64> {
    match env_opt(key) {
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|err| CoreError::Validation(format!("invalid {key} '{raw}': {err}"))),
        None => Ok(default),
    }
}

fn parse_bool_env(key: &str, default: bool) -> CoreResult<bool> {
    match env_opt(key) {
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(true),
            "false" | "0" | "no" => Ok(false),
            _ => Err(CoreError::Validation(format!(
                "invalid boolean for {key}: '{raw}'"
            ))),
        },
        None => Ok(default),
    }
}
