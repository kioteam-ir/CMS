use async_trait::async_trait;
use cms_core::{CommentId, CoreResult, ExternalUserId, PageRequest, PostId};

use crate::Comment;

/// Local outbound seam checking whether a target post exists before accepting
/// likes or comments, without coupling `cms-engagement` directly to `cms-blog`.
#[async_trait]
pub trait PostExistenceChecker: Send + Sync {
    async fn post_exists(&self, post_id: PostId) -> CoreResult<bool>;
}

/// Persistence seam for post comments.
#[async_trait]
pub trait CommentRepository: Send + Sync {
    async fn create(&self, comment: Comment) -> CoreResult<Comment>;
    async fn find_by_id(&self, id: CommentId) -> CoreResult<Option<Comment>>;
    async fn list_by_post(
        &self,
        post_id: PostId,
        page: PageRequest,
    ) -> CoreResult<(Vec<Comment>, u64)>;
    async fn update(&self, comment: Comment) -> CoreResult<Comment>;
    async fn delete(&self, id: CommentId) -> CoreResult<bool>;
}

/// Persistence seam for post likes.
#[async_trait]
pub trait LikeRepository: Send + Sync {
    async fn add_like(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<()>;
    async fn remove_like(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<()>;
    async fn has_liked(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<bool>;
    async fn count_by_post(&self, post_id: PostId) -> CoreResult<u64>;
}
