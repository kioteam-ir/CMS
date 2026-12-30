use async_trait::async_trait;
use cms_core::{CoreResult, PageRequest, PostId};

use crate::{Post, PostFilter};

/// Persistence seam for blog posts.
#[async_trait]
pub trait PostRepository: Send + Sync {
    async fn create(&self, post: Post) -> CoreResult<Post>;
    async fn find_by_id(&self, id: PostId) -> CoreResult<Option<Post>>;
    async fn find_by_slug(&self, slug: &str) -> CoreResult<Option<Post>>;
    async fn list(&self, filter: PostFilter, page: PageRequest) -> CoreResult<(Vec<Post>, u64)>;
    async fn update(&self, post: Post) -> CoreResult<Post>;
    async fn delete(&self, id: PostId) -> CoreResult<bool>;
    async fn exists(&self, id: PostId) -> CoreResult<bool>;
}
