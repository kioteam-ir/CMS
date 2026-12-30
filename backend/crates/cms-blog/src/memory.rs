use std::collections::HashMap;
use std::sync::RwLock;

use async_trait::async_trait;
use cms_core::{CoreError, CoreResult, PageRequest, PostId};

use crate::{Post, PostFilter, PostRepository};

#[derive(Debug, Default)]
pub struct InMemoryPostRepository {
    store: RwLock<HashMap<PostId, Post>>,
}

impl InMemoryPostRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl PostRepository for InMemoryPostRepository {
    async fn create(&self, post: Post) -> CoreResult<Post> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;

        if guard.values().any(|existing| existing.slug == post.slug) {
            return Err(CoreError::Conflict(format!(
                "post slug '{}' already exists",
                post.slug
            )));
        }

        guard.insert(post.id, post.clone());
        Ok(post)
    }

    async fn find_by_id(&self, id: PostId) -> CoreResult<Option<Post>> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;
        Ok(guard.get(&id).cloned())
    }

    async fn find_by_slug(&self, slug: &str) -> CoreResult<Option<Post>> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;
        Ok(guard.values().find(|p| p.slug == slug).cloned())
    }

    async fn list(&self, filter: PostFilter, page: PageRequest) -> CoreResult<(Vec<Post>, u64)> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;

        let mut filtered: Vec<Post> = guard
            .values()
            .filter(|post| {
                filter.status.is_none_or(|required| post.status == required)
                    && filter
                        .author_id
                        .as_ref()
                        .is_none_or(|required| &post.author_id == required)
            })
            .cloned()
            .collect();

        filtered.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        let total = filtered.len() as u64;
        let items = filtered
            .into_iter()
            .skip(page.offset())
            .take(page.limit())
            .collect();

        Ok((items, total))
    }

    async fn update(&self, post: Post) -> CoreResult<Post> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;

        if !guard.contains_key(&post.id) {
            return Err(CoreError::not_found("post", post.id.to_string()));
        }

        if guard
            .values()
            .any(|existing| existing.id != post.id && existing.slug == post.slug)
        {
            return Err(CoreError::Conflict(format!(
                "post slug '{}' already exists",
                post.slug
            )));
        }

        guard.insert(post.id, post.clone());
        Ok(post)
    }

    async fn delete(&self, id: PostId) -> CoreResult<bool> {
        let mut guard = self
            .store
            .write()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;
        Ok(guard.remove(&id).is_some())
    }

    async fn exists(&self, id: PostId) -> CoreResult<bool> {
        let guard = self
            .store
            .read()
            .map_err(|_| CoreError::Storage("post store lock poisoned".into()))?;
        Ok(guard.contains_key(&id))
    }
}
