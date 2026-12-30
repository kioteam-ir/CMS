use std::collections::HashMap;
use std::sync::RwLock;

use async_trait::async_trait;
use cms_core::{CoreError, CoreResult, ExternalUserId};

use crate::{AuthorProfile, AuthorRepository};

#[derive(Debug, Default)]
pub struct InMemoryAuthorRepository {
    store: RwLock<HashMap<ExternalUserId, AuthorProfile>>,
}

impl InMemoryAuthorRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AuthorRepository for InMemoryAuthorRepository {
    async fn find_by_user_id(&self, user_id: &ExternalUserId) -> CoreResult<Option<AuthorProfile>> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("author store lock poisoned".into()))?;
        Ok(guard.get(user_id).cloned())
    }

    async fn find_many(
        &self,
        user_ids: &[ExternalUserId],
    ) -> CoreResult<HashMap<ExternalUserId, AuthorProfile>> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("author store lock poisoned".into()))?;

        let mut result = HashMap::new();
        for id in user_ids {
            if let Some(profile) = guard.get(id) {
                result.insert(id.clone(), profile.clone());
            }
        }
        Ok(result)
    }

    async fn upsert(&self, profile: AuthorProfile) -> CoreResult<AuthorProfile> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("author store lock poisoned".into()))?;
        guard.insert(profile.user_id.clone(), profile.clone());
        Ok(profile)
    }
}
