use chrono::{DateTime, Utc};
use cms_core::{AuthorSummary, CommentId, CoreError, CoreResult, ExternalUserId, PostId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const MAX_COMMENT_LEN: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Comment {
    pub id: CommentId,
    pub post_id: PostId,
    pub author_id: ExternalUserId,
    pub body: String,
    pub is_edited: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct CommentView {
    #[serde(flatten)]
    pub comment: Comment,
    pub author: Option<AuthorSummary>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateCommentInput {
    pub body: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateCommentInput {
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LikeStatus {
    pub post_id: PostId,
    pub total_likes: u64,
    pub liked_by_me: bool,
}

pub fn validate_comment_body(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_COMMENT_LEN {
        return Err(CoreError::Validation(format!(
            "comment body must be between 1 and {MAX_COMMENT_LEN} characters"
        )));
    }
    Ok(trimmed.to_owned())
}
