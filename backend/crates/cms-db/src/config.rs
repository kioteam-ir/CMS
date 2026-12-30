use cms_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

/// Supported host database engines.
///
/// The CMS attaches to the host application's existing database rather than
/// requiring a dedicated database server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseEngine {
    Postgres,
    MySql,
    Sqlite,
    InMemory,
}

impl DatabaseEngine {
    pub fn from_url(url: &str) -> CoreResult<Self> {
        let lower = url.trim().to_ascii_lowercase();
        if lower.starts_with("postgres://") || lower.starts_with("postgresql://") {
            Ok(Self::Postgres)
        } else if lower.starts_with("mysql://") || lower.starts_with("mariadb://") {
            Ok(Self::MySql)
        } else if lower.starts_with("sqlite://") || lower.starts_with("sqlite:") {
            Ok(Self::Sqlite)
        } else if lower.starts_with("memory://") {
            Ok(Self::InMemory)
        } else {
            Err(CoreError::Validation(format!(
                "unsupported database URL scheme: {url}"
            )))
        }
    }

    pub fn parse_override(value: &str) -> CoreResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "postgres" | "postgresql" => Ok(Self::Postgres),
            "mysql" | "mariadb" => Ok(Self::MySql),
            "sqlite" => Ok(Self::Sqlite),
            "memory" | "in_memory" | "in-memory" => Ok(Self::InMemory),
            other => Err(CoreError::Validation(format!(
                "unsupported database engine: {other}"
            ))),
        }
    }
}

/// Namespace isolation rules preventing CMS tables and migrations from
/// colliding with the host application's own schema or migration tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageNamespace {
    /// Optional schema name (e.g., `cms` on PostgreSQL).
    pub schema: Option<String>,
    /// Prefix prepended to every CMS table (default: `cms_`).
    pub table_prefix: String,
    /// Isolated migration ledger table (default: `_cms_schema_migrations`).
    pub migrations_table: String,
}

impl Default for StorageNamespace {
    fn default() -> Self {
        Self {
            schema: None,
            table_prefix: "cms_".to_owned(),
            migrations_table: "_cms_schema_migrations".to_owned(),
        }
    }
}

impl StorageNamespace {
    pub fn validate(&self) -> CoreResult<()> {
        if let Some(schema) = &self.schema {
            validate_sql_identifier("schema", schema)?;
        }
        if !self.table_prefix.is_empty() {
            validate_sql_identifier("table_prefix", &self.table_prefix)?;
        }
        validate_sql_identifier("migrations_table", &self.migrations_table)?;
        Ok(())
    }

    /// Resolves a logical table name (e.g. `posts`) into its isolated physical
    /// identifier (e.g. `cms.cms_posts` or `cms_posts`).
    pub fn table(&self, base_name: &str) -> CoreResult<String> {
        self.validate()?;
        validate_sql_identifier("table", base_name)?;
        let prefixed = format!("{}{}", self.table_prefix, base_name);
        validate_sql_identifier("prefixed_table", &prefixed)?;
        Ok(self.qualify(&prefixed))
    }

    pub fn migrations_table_qualified(&self) -> CoreResult<String> {
        self.validate()?;
        Ok(self.qualify(&self.migrations_table))
    }

    fn qualify(&self, identifier: &str) -> String {
        match &self.schema {
            Some(schema) => format!("{schema}.{identifier}"),
            None => identifier.to_owned(),
        }
    }
}

fn validate_sql_identifier(label: &str, value: &str) -> CoreResult<()> {
    if value.is_empty() || value.len() > 63 {
        return Err(CoreError::Validation(format!(
            "invalid SQL identifier for {label}: length must be between 1 and 63"
        )));
    }
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(CoreError::Validation(format!(
            "invalid SQL identifier for {label}: empty"
        )));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(CoreError::Validation(format!(
            "invalid SQL identifier for {label}: must start with ASCII letter or '_'"
        )));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(CoreError::Validation(format!(
            "invalid SQL identifier for {label}: only ASCII letters, digits, and '_' allowed"
        )));
    }
    Ok(())
}

/// Conservative connection pool settings so the CMS does not starve the host
/// application's shared database connection budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolConfig {
    pub max_connections: u32,
    pub min_connections: u32,
    pub connect_timeout_secs: u64,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            max_connections: 5,
            min_connections: 1,
            connect_timeout_secs: 5,
        }
    }
}

/// Host database connection configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub url: String,
    pub engine: DatabaseEngine,
    pub namespace: StorageNamespace,
    pub pool: PoolConfig,
    pub auto_migrate: bool,
}

impl DatabaseConfig {
    pub fn in_memory() -> Self {
        Self {
            url: "memory://local".to_owned(),
            engine: DatabaseEngine::InMemory,
            namespace: StorageNamespace::default(),
            pool: PoolConfig::default(),
            auto_migrate: true,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.url.trim().is_empty() {
            return Err(CoreError::Validation(
                "DATABASE_URL must not be empty".into(),
            ));
        }
        if self.pool.max_connections == 0 {
            return Err(CoreError::Validation(
                "database max_connections must be at least 1".into(),
            ));
        }
        if self.pool.min_connections > self.pool.max_connections {
            return Err(CoreError::Validation(
                "database min_connections cannot exceed max_connections".into(),
            ));
        }
        self.namespace.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualifies_tables_with_prefix_and_optional_schema() {
        let ns = StorageNamespace {
            schema: Some("cms".into()),
            table_prefix: "cms_".into(),
            migrations_table: "_cms_schema_migrations".into(),
        };
        assert_eq!(ns.table("posts").unwrap(), "cms.cms_posts");
        assert_eq!(
            ns.migrations_table_qualified().unwrap(),
            "cms._cms_schema_migrations"
        );
    }

    #[test]
    fn rejects_unsafe_sql_identifiers() {
        let ns = StorageNamespace {
            schema: Some("public; DROP TABLE users".into()),
            ..StorageNamespace::default()
        };
        assert!(ns.validate().is_err());
    }

    #[test]
    fn detects_engine_from_host_url() {
        assert_eq!(
            DatabaseEngine::from_url("postgres://user:pass@db:5432/app").unwrap(),
            DatabaseEngine::Postgres
        );
        assert_eq!(
            DatabaseEngine::from_url("mysql://user:pass@db:3306/app").unwrap(),
            DatabaseEngine::MySql
        );
        assert_eq!(
            DatabaseEngine::from_url("sqlite://data/app.db").unwrap(),
            DatabaseEngine::Sqlite
        );
        assert_eq!(
            DatabaseEngine::from_url("memory://local").unwrap(),
            DatabaseEngine::InMemory
        );
    }
}
