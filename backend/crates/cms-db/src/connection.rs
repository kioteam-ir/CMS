use async_trait::async_trait;
use cms_core::CoreResult;

use crate::{DatabaseConfig, DatabaseEngine, StorageNamespace};

/// Seam representing an active connection to the host database.
///
/// Concrete SQL engine adapters (PostgreSQL, MySQL, SQLite) implement this
/// trait alongside module-specific repository adapters.
#[async_trait]
pub trait DatabaseHandle: Send + Sync {
    fn engine(&self) -> DatabaseEngine;
    fn namespace(&self) -> &StorageNamespace;
    async fn health_check(&self) -> CoreResult<()>;
}

/// Lightweight in-memory handle used during local development, bootstrapping,
/// and fast integration tests before wiring a concrete SQL driver.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDatabase {
    namespace: StorageNamespace,
}

impl InMemoryDatabase {
    pub fn from_config(config: &DatabaseConfig) -> CoreResult<Self> {
        config.validate()?;
        Ok(Self {
            namespace: config.namespace.clone(),
        })
    }
}

#[async_trait]
impl DatabaseHandle for InMemoryDatabase {
    fn engine(&self) -> DatabaseEngine {
        DatabaseEngine::InMemory
    }

    fn namespace(&self) -> &StorageNamespace {
        &self.namespace
    }

    async fn health_check(&self) -> CoreResult<()> {
        Ok(())
    }
}
