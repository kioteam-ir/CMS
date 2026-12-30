use std::collections::HashMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{CoreResult, ExternalUserId};

/// Public author metadata attached to posts and comments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AuthorSummary {
    pub user_id: ExternalUserId,
    pub display_name: String,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
}

/// Cross-module read seam for resolving author display information without
/// coupling blog or engagement crates to how author profiles are stored
/// (CMS-managed table, host users table mapping, or in-memory test adapter).
#[async_trait]
pub trait AuthorLookup: Send + Sync {
    async fn get_author(&self, user_id: &ExternalUserId) -> CoreResult<Option<AuthorSummary>>;

    async fn get_authors(
        &self,
        user_ids: &[ExternalUserId],
    ) -> CoreResult<HashMap<ExternalUserId, AuthorSummary>>;
}
