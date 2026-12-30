use async_trait::async_trait;
use cms_core::CoreResult;

use crate::StorageNamespace;

/// Versioned schema migration owned by a specific CMS feature module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migration {
    pub module: &'static str,
    pub version: u32,
    pub name: &'static str,
    /// SQL template that may reference `{table_prefix}` and `{schema}`.
    pub up_sql_template: &'static str,
}

impl Migration {
    /// Renders SQL template placeholders using the active host storage namespace.
    pub fn render_sql(&self, namespace: &StorageNamespace) -> CoreResult<String> {
        namespace.validate()?;
        let schema_prefix = namespace
            .schema
            .as_deref()
            .map(|s| format!("{s}."))
            .unwrap_or_default();

        Ok(self
            .up_sql_template
            .replace("{schema_prefix}", &schema_prefix)
            .replace("{table_prefix}", &namespace.table_prefix))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedMigration {
    pub module: String,
    pub version: u32,
    pub name: String,
}

/// Ordered registry collecting migrations registered by every enabled module.
#[derive(Debug, Default, Clone)]
pub struct MigrationRegistry {
    migrations: Vec<Migration>,
}

impl MigrationRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, migration: Migration) {
        self.migrations.push(migration);
    }

    pub fn extend(&mut self, migrations: impl IntoIterator<Item = Migration>) {
        self.migrations.extend(migrations);
    }

    pub fn all(&self) -> &[Migration] {
        &self.migrations
    }
}

/// Seam for applying module migrations into the host DB using the isolated
/// CMS migrations table (`StorageNamespace::migrations_table`).
#[async_trait]
pub trait MigrationRunner: Send + Sync {
    async fn run_pending(
        &self,
        namespace: &StorageNamespace,
        registry: &MigrationRegistry,
    ) -> CoreResult<Vec<AppliedMigration>>;
}
