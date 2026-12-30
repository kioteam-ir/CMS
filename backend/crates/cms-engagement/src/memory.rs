use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

use async_trait::async_trait;
use cms_core::{CommentId, CoreError, CoreResult, ExternalUserId, PageRequest, PostId};

use crate::{Comment, CommentRepository, LikeRepository};

#[derive(Debug, Default)]
pub struct InMemoryCommentRepository {
    store: RwLock<HashMap<CommentId, Comment>>,
}

impl InMemoryCommentRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl CommentRepository for InMemoryCommentRepository {
    async fn create(&self, comment: Comment) -> CoreResult<Comment> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("comment store lock poisoned".into()))?;
        guard.insert(comment.id, comment.clone());
        Ok(comment)
    }

    async fn find_by_id(&self, id: CommentId) -> CoreResult<Option<Comment>> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("comment store lock poisoned".into()))?;
        Ok(guard.get(&id).cloned())
    }

    async fn list_by_post(
        &self,
        post_id: PostId,
        page: PageRequest,
    ) -> CoreResult<(Vec<Comment>, u64)> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("comment store lock poisoned".into()))?;

        let mut matching: Vec<Comment> = guard
            .values()
            .filter(|c| c.post_id == post_id)
            .cloned()
            .collect();

        matching.sort_by_key(|a| a.created_at);
        let total = matching.len() as u64;
        let items = matching
            .into_iter()
            .skip(page.offset())
            .take(page.limit())
            .collect();

        Ok((items, total))
    }

    async fn update(&self, comment: Comment) -> CoreResult<Comment> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("comment store lock poisoned".into()))?;
        if !guard.contains_key(&comment.id) {
            return Err(CoreError::not_found("comment", comment.id.to_string()));
        }
        guard.insert(comment.id, comment.clone());
        Ok(comment)
    }

    async fn delete(&self, id: CommentId) -> CoreResult<bool> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("comment store lock poisoned".into()))?;
        Ok(guard.remove(&id).is_some())
    }
}

#[derive(Debug, Default)]
pub struct InMemoryLikeRepository {
    store: RwLock<HashMap<PostId, HashSet<ExternalUserId>>>,
}

impl InMemoryLikeRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl LikeRepository for InMemoryLikeRepository {
    async fn add_like(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<()> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("like store lock poisoned".into()))?;
        guard.entry(post_id).or_default().insert(user_id.clone());
        Ok(())
    }

    async fn remove_like(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<()> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("like store lock poisoned".into()))?;
        if let Some(users) = guard.get_mut(&post_id) {
            users.remove(user_id);
        }
        Ok(())
    }

    async fn has_liked(&self, post_id: PostId, user_id: &ExternalUserId) -> CoreResult<bool> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("like store lock poisoned".into()))?;
        Ok(guard
            .get(&post_id)
            .is_some_and(|users| users.contains(user_id)))
    }

    async fn count_by_post(&self, post_id: PostId) -> CoreResult<u64> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("like store lock poisoned".into()))?;
        Ok(guard.get(&post_id).map_or(0, |users| users.len() as u64))
    }
}
