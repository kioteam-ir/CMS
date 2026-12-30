use std::env;
use std::net::SocketAddr;

use cms_auth::{ClaimMapping, JwtAlgorithm, JwtConfig, JwtKeyMaterial, default_cookie_names};
use cms_core::{CoreError, CoreResult};
use cms_db::{DatabaseConfig, DatabaseEngine, PoolConfig, StorageNamespace};

/// 12-factor environment configuration designed for embedding the CMS container
/// directly inside any host application's Docker setup.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub api_prefix: String,
    pub cors_origins: Vec<String>,
    pub database: DatabaseConfig,
    pub jwt: JwtConfig,
}

impl ServerConfig {
    pub fn from_env() -> CoreResult<Self> {
        let bind_raw = env_or("CMS_BIND_ADDR", "0.0.0.0:8080");
        let bind_addr: SocketAddr = bind_raw.parse().map_err(|err| {
            CoreError::Validation(format!("invalid CMS_BIND_ADDR '{bind_raw}': {err}"))
        })?;

        let api_prefix = normalize_api_prefix(&env_or("CMS_API_PREFIX", "/api/v1"));
        let cors_origins = parse_csv(&env_or("CMS_CORS_ORIGINS", "*"));

        let database = load_database_config()?;
        let jwt = load_jwt_config()?;

        Ok(Self {
            bind_addr,
            api_prefix,
            cors_origins,
            database,
            jwt,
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

fn load_jwt_config() -> CoreResult<JwtConfig> {
    let algorithm = JwtAlgorithm::parse(&env_or("CMS_JWT_ALGORITHM", "HS256"))?;
    let key = if algorithm.is_symmetric() {
        let secret = env_opt("CMS_JWT_SECRET").ok_or_else(|| {
            CoreError::Validation(
                "CMS_JWT_SECRET is required when using symmetric HS* JWT algorithms".into(),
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

    let default_claims = ClaimMapping::default();
    let admin_roles = match env_opt("CMS_JWT_ADMIN_ROLES") {
        Some(raw) => parse_csv(&raw),
        None => default_claims.admin_roles,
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
    };

    let cookie_names = env_opt("CMS_JWT_COOKIE_NAMES")
        .or_else(|| env_opt("CMS_JWT_COOKIE_NAME"))
        .map(|raw| parse_csv(&raw))
        .unwrap_or_else(default_cookie_names);

    Ok(JwtConfig {
        algorithm,
        key,
        issuer: env_opt("CMS_JWT_ISSUER"),
        audience: env_opt("CMS_JWT_AUDIENCE"),
        leeway_secs: parse_u64_env("CMS_JWT_LEEWAY_SECS", 60)?,
        cookie_names,
        claims,
    })
}

fn normalize_api_prefix(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        String::new()
    } else if trimmed.starts_with('/') {
        trimmed.to_owned()
    } else {
        format!("/{trimmed}")
    }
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
