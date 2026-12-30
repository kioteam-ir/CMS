use std::collections::HashMap;

use async_trait::async_trait;
use cms_core::{CoreResult, ExternalUserId};

use crate::AuthorProfile;

/// Persistence seam for author metadata.
///
/// Adapters may persist into a CMS-prefixed table in the host database, map
/// read-only onto the host application's existing `users` table, or run in memory.
#[async_trait]
pub trait AuthorRepository: Send + Sync {
    async fn find_by_user_id(&self, user_id: &ExternalUserId) -> CoreResult<Option<AuthorProfile>>;

    async fn find_many(
        &self,
        user_ids: &[ExternalUserId],
    ) -> CoreResult<HashMap<ExternalUserId, AuthorProfile>>;

    async fn upsert(&self, profile: AuthorProfile) -> CoreResult<AuthorProfile>;
}
