use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ExternalUserId;

/// Fine-grained CMS permissions checked across domain modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    PostCreate,
    PostEditOwn,
    PostEditAny,
    PostDeleteAny,
    PostPublish,
    CommentModerate,
    AuthorManage,
}

impl Permission {
    /// Parses host-application permission strings into CMS permissions.
    ///
    /// Accepts both unprefixed (`posts:create`) and namespaced (`cms:posts:create`) forms.
    pub fn from_claim_str(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase();
        let stripped = normalized.strip_prefix("cms:").unwrap_or(&normalized);

        match stripped {
            "posts:create" | "post:create" | "post_create" => Some(Self::PostCreate),
            "posts:edit_own" | "post:edit_own" | "post_edit_own" => Some(Self::PostEditOwn),
            "posts:edit_any" | "posts:edit" | "post:edit_any" | "post_edit_any" => {
                Some(Self::PostEditAny)
            }
            "posts:delete_any" | "posts:delete" | "post:delete_any" | "post_delete_any" => {
                Some(Self::PostDeleteAny)
            }
            "posts:publish" | "post:publish" | "post_publish" => Some(Self::PostPublish),
            "comments:moderate" | "comment:moderate" | "comment_moderate" => {
                Some(Self::CommentModerate)
            }
            "authors:manage" | "author:manage" | "author_manage" => Some(Self::AuthorManage),
            _ => None,
        }
    }
}

/// Verified caller identity extracted from the host application's JWT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Actor {
    pub user_id: ExternalUserId,
    pub roles: Vec<String>,
    pub permissions: Vec<Permission>,
    pub is_admin: bool,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

impl Actor {
    pub fn can(&self, permission: Permission) -> bool {
        self.is_admin || self.permissions.contains(&permission)
    }

    /// Returns true if the actor is allowed to enter the `blog/admin` surface
    /// (either an administrator or holding at least one explicit CMS permission).
    pub fn has_admin_surface_access(&self) -> bool {
        self.is_admin || !self.permissions.is_empty()
    }

    pub fn is_owner_of(&self, owner_id: &ExternalUserId) -> bool {
        &self.user_id == owner_id
    }
}
