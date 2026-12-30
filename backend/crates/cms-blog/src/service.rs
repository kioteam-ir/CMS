use std::sync::Arc;

use chrono::Utc;
use cms_auth::require_permission;
use cms_core::{
    Actor, AuthorLookup, CoreError, CoreResult, PageRequest, PageResponse, Permission, PostId,
};

use crate::domain::{normalize_slug, normalize_summary, validate_body, validate_title};
use crate::{
    CreatePostInput, Post, PostFilter, PostRepository, PostStatus, PostView, UpdatePostInput,
};

pub struct BlogService {
    repo: Arc<dyn PostRepository>,
    authors: Arc<dyn AuthorLookup>,
}

impl BlogService {
    pub fn new(repo: Arc<dyn PostRepository>, authors: Arc<dyn AuthorLookup>) -> Self {
        Self { repo, authors }
    }

    /// Public endpoint use case: lists published posts with author details.
    pub async fn list_published(&self, page: PageRequest) -> CoreResult<PageResponse<PostView>> {
        let filter = PostFilter {
            status: Some(PostStatus::Published),
            author_id: None,
        };
        let (posts, total) = self.repo.list(filter, page.normalized()).await?;
        let views = self.enrich_many(posts).await?;
        Ok(PageResponse::new(views, total, page))
    }

    /// Public endpoint use case: fetches a single published post by ID.
    pub async fn get_published_by_id(&self, id: PostId) -> CoreResult<PostView> {
        let post = self
            .repo
            .find_by_id(id)
            .await?
            .filter(|p| p.status == PostStatus::Published)
            .ok_or_else(|| CoreError::not_found("post", id.to_string()))?;

        self.enrich_one(post).await
    }

    /// Public endpoint use case: fetches a single published post by slug.
    pub async fn get_published_by_slug(&self, slug: &str) -> CoreResult<PostView> {
        let post = self
            .repo
            .find_by_slug(slug)
            .await?
            .filter(|p| p.status == PostStatus::Published)
            .ok_or_else(|| CoreError::not_found("post", slug))?;

        self.enrich_one(post).await
    }

    /// Admin/editor use case: lists posts across all statuses.
    pub async fn list_admin(
        &self,
        actor: &Actor,
        filter: PostFilter,
        page: PageRequest,
    ) -> CoreResult<PageResponse<PostView>> {
        if !(actor.is_admin
            || actor.can(Permission::PostCreate)
            || actor.can(Permission::PostEditAny))
        {
            return Err(CoreError::Forbidden(
                "insufficient permissions to list admin posts".into(),
            ));
        }

        let (posts, total) = self.repo.list(filter, page.normalized()).await?;
        let views = self.enrich_many(posts).await?;
        Ok(PageResponse::new(views, total, page))
    }

    /// Admin/editor use case: retrieves any post (including drafts/archived) by ID.
    pub async fn get_by_id_admin(&self, actor: &Actor, id: PostId) -> CoreResult<PostView> {
        let post = self
            .repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| CoreError::not_found("post", id.to_string()))?;

        if !(actor.is_admin
            || actor.can(Permission::PostEditAny)
            || actor.is_owner_of(&post.author_id))
        {
            return Err(CoreError::Forbidden(
                "insufficient permissions to inspect this post".into(),
            ));
        }

        self.enrich_one(post).await
    }

    /// Admin/author use case: creates a new blog post.
    pub async fn create_post(&self, actor: &Actor, input: CreatePostInput) -> CoreResult<PostView> {
        require_permission(actor, Permission::PostCreate)?;

        let status = input.status.unwrap_or(PostStatus::Draft);
        if status == PostStatus::Published {
            require_permission(actor, Permission::PostPublish)?;
        }

        let title = validate_title(&input.title)?;
        let body = validate_body(&input.body)?;
        let slug = match input.slug.as_deref() {
            Some(custom) => normalize_slug(custom)?,
            None => normalize_slug(&title)?,
        };

        let now = Utc::now();
        let post = Post {
            id: PostId::new(),
            slug,
            title,
            summary: normalize_summary(input.summary),
            body,
            author_id: actor.user_id.clone(),
            status,
            created_at: now,
            updated_at: now,
            published_at: (status == PostStatus::Published).then_some(now),
        };

        let created = self.repo.create(post).await?;
        self.enrich_one(created).await
    }

    /// Admin/author use case: edits an existing blog post.
    pub async fn update_post(
        &self,
        actor: &Actor,
        id: PostId,
        input: UpdatePostInput,
    ) -> CoreResult<PostView> {
        let mut post = self
            .repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| CoreError::not_found("post", id.to_string()))?;

        let can_edit = actor.can(Permission::PostEditAny)
            || (actor.is_owner_of(&post.author_id) && actor.can(Permission::PostEditOwn));

        if !can_edit {
            return Err(CoreError::Forbidden(
                "you do not have permission to edit this post".into(),
            ));
        }

        if let Some(title) = input.title {
            post.title = validate_title(&title)?;
        }
        if let Some(slug) = input.slug {
            post.slug = normalize_slug(&slug)?;
        }
        if let Some(summary) = input.summary {
            post.summary = normalize_summary(Some(summary));
        }
        if let Some(body) = input.body {
            post.body = validate_body(&body)?;
        }
        if let Some(new_status) = input.status {
            if new_status == PostStatus::Published && post.status != PostStatus::Published {
                require_permission(actor, Permission::PostPublish)?;
                post.published_at = Some(Utc::now());
            }
            post.status = new_status;
        }

        post.updated_at = Utc::now();
        let updated = self.repo.update(post).await?;
        self.enrich_one(updated).await
    }

    /// Admin use case: deletes a blog post.
    pub async fn delete_post(&self, actor: &Actor, id: PostId) -> CoreResult<()> {
        require_permission(actor, Permission::PostDeleteAny)?;
        let deleted = self.repo.delete(id).await?;
        if !deleted {
            return Err(CoreError::not_found("post", id.to_string()));
        }
        Ok(())
    }

    /// Cross-module query helper used by composition root to check whether a post
    /// exists and is publicly published (excluding drafts and archived posts).
    pub async fn is_published(&self, id: PostId) -> CoreResult<bool> {
        Ok(self
            .repo
            .find_by_id(id)
            .await?
            .is_some_and(|post| post.status == PostStatus::Published))
    }

    async fn enrich_one(&self, post: Post) -> CoreResult<PostView> {
        let author = self.authors.get_author(&post.author_id).await?;
        Ok(PostView { post, author })
    }

    async fn enrich_many(&self, posts: Vec<Post>) -> CoreResult<Vec<PostView>> {
        let author_ids: Vec<_> = posts.iter().map(|p| p.author_id.clone()).collect();
        let authors = self.authors.get_authors(&author_ids).await?;

        Ok(posts
            .into_iter()
            .map(|post| {
                let author = authors.get(&post.author_id).cloned();
                PostView { post, author }
            })
            .collect())
    }
}
