use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use cms_auth::require_owner_or_permission;
use cms_core::{
    Actor, AuthorLookup, AuthorSummary, CoreError, CoreResult, ExternalUserId, Permission,
};

use crate::{AuthorProfile, AuthorRepository, UpsertAuthorInput};

pub struct AuthorService {
    repo: Arc<dyn AuthorRepository>,
}

impl AuthorService {
    pub fn new(repo: Arc<dyn AuthorRepository>) -> Self {
        Self { repo }
    }

    pub async fn get_profile(&self, user_id: &ExternalUserId) -> CoreResult<AuthorProfile> {
        self.repo
            .find_by_user_id(user_id)
            .await?
            .ok_or_else(|| CoreError::not_found("author", user_id.to_string()))
    }

    pub async fn upsert_profile(
        &self,
        actor: &Actor,
        target_user_id: ExternalUserId,
        input: UpsertAuthorInput,
    ) -> CoreResult<AuthorProfile> {
        require_owner_or_permission(actor, &target_user_id, Permission::AuthorManage)?;
        let normalized = input.validate_and_normalize()?;

        let profile = AuthorProfile {
            user_id: target_user_id,
            display_name: normalized.display_name,
            bio: normalized.bio,
            avatar_url: normalized.avatar_url,
            website_url: normalized.website_url,
            updated_at: Utc::now(),
        };

        self.repo.upsert(profile).await
    }
}

#[async_trait]
impl AuthorLookup for AuthorService {
    async fn get_author(&self, user_id: &ExternalUserId) -> CoreResult<Option<AuthorSummary>> {
        Ok(self.repo.find_by_user_id(user_id).await?.map(Into::into))
    }

    async fn get_authors(
        &self,
        user_ids: &[ExternalUserId],
    ) -> CoreResult<HashMap<ExternalUserId, AuthorSummary>> {
        let profiles = self.repo.find_many(user_ids).await?;
        Ok(profiles
            .into_iter()
            .map(|(id, profile)| (id, profile.into()))
            .collect())
    }
}
