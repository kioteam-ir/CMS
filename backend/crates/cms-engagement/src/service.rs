use std::sync::Arc;

use chrono::Utc;
use cms_auth::require_owner_or_permission;
use cms_core::{
    Actor, AuthorLookup, CommentId, CoreError, CoreResult, PageRequest, PageResponse, Permission,
    PostId,
};

use crate::domain::validate_comment_body;
use crate::{
    Comment, CommentRepository, CommentView, CreateCommentInput, LikeRepository, LikeStatus,
    PostExistenceChecker, UpdateCommentInput,
};

pub struct EngagementService {
    posts: Arc<dyn PostExistenceChecker>,
    comments: Arc<dyn CommentRepository>,
    likes: Arc<dyn LikeRepository>,
    authors: Arc<dyn AuthorLookup>,
}

impl EngagementService {
    pub fn new(
        posts: Arc<dyn PostExistenceChecker>,
        comments: Arc<dyn CommentRepository>,
        likes: Arc<dyn LikeRepository>,
        authors: Arc<dyn AuthorLookup>,
    ) -> Self {
        Self {
            posts,
            comments,
            likes,
            authors,
        }
    }

    pub async fn list_comments(
        &self,
        post_id: PostId,
        page: PageRequest,
    ) -> CoreResult<PageResponse<CommentView>> {
        self.ensure_post_exists(post_id).await?;
        let (comments, total) = self
            .comments
            .list_by_post(post_id, page.normalized())
            .await?;
        let views = self.enrich_comments(comments).await?;
        Ok(PageResponse::new(views, total, page))
    }

    pub async fn add_comment(
        &self,
        actor: &Actor,
        post_id: PostId,
        input: CreateCommentInput,
    ) -> CoreResult<CommentView> {
        self.ensure_post_exists(post_id).await?;
        let body = validate_comment_body(&input.body)?;
        let now = Utc::now();

        let comment = Comment {
            id: CommentId::new(),
            post_id,
            author_id: actor.user_id.clone(),
            body,
            is_edited: false,
            created_at: now,
            updated_at: now,
        };

        let created = self.comments.create(comment).await?;
        self.enrich_comment(created).await
    }

    pub async fn edit_comment(
        &self,
        actor: &Actor,
        comment_id: CommentId,
        input: UpdateCommentInput,
    ) -> CoreResult<CommentView> {
        let mut comment = self
            .comments
            .find_by_id(comment_id)
            .await?
            .ok_or_else(|| CoreError::not_found("comment", comment_id.to_string()))?;

        require_owner_or_permission(actor, &comment.author_id, Permission::CommentModerate)?;

        comment.body = validate_comment_body(&input.body)?;
        comment.is_edited = true;
        comment.updated_at = Utc::now();

        let updated = self.comments.update(comment).await?;
        self.enrich_comment(updated).await
    }

    pub async fn delete_comment(&self, actor: &Actor, comment_id: CommentId) -> CoreResult<()> {
        let comment = self
            .comments
            .find_by_id(comment_id)
            .await?
            .ok_or_else(|| CoreError::not_found("comment", comment_id.to_string()))?;

        require_owner_or_permission(actor, &comment.author_id, Permission::CommentModerate)?;
        self.comments.delete(comment_id).await?;
        Ok(())
    }

    pub async fn get_like_status(
        &self,
        post_id: PostId,
        actor: Option<&Actor>,
    ) -> CoreResult<LikeStatus> {
        self.ensure_post_exists(post_id).await?;
        let total_likes = self.likes.count_by_post(post_id).await?;
        let liked_by_me = match actor {
            Some(user) => self.likes.has_liked(post_id, &user.user_id).await?,
            None => false,
        };

        Ok(LikeStatus {
            post_id,
            total_likes,
            liked_by_me,
        })
    }

    pub async fn like_post(&self, actor: &Actor, post_id: PostId) -> CoreResult<LikeStatus> {
        self.ensure_post_exists(post_id).await?;
        self.likes.add_like(post_id, &actor.user_id).await?;
        let total_likes = self.likes.count_by_post(post_id).await?;
        Ok(LikeStatus {
            post_id,
            total_likes,
            liked_by_me: true,
        })
    }

    pub async fn unlike_post(&self, actor: &Actor, post_id: PostId) -> CoreResult<LikeStatus> {
        self.ensure_post_exists(post_id).await?;
        self.likes.remove_like(post_id, &actor.user_id).await?;
        let total_likes = self.likes.count_by_post(post_id).await?;
        Ok(LikeStatus {
            post_id,
            total_likes,
            liked_by_me: false,
        })
    }

    async fn ensure_post_exists(&self, post_id: PostId) -> CoreResult<()> {
        if !self.posts.post_exists(post_id).await? {
            return Err(CoreError::not_found("post", post_id.to_string()));
        }
        Ok(())
    }

    async fn enrich_comment(&self, comment: Comment) -> CoreResult<CommentView> {
        let author = self.authors.get_author(&comment.author_id).await?;
        Ok(CommentView { comment, author })
    }

    async fn enrich_comments(&self, comments: Vec<Comment>) -> CoreResult<Vec<CommentView>> {
        let author_ids: Vec<_> = comments.iter().map(|c| c.author_id.clone()).collect();
        let authors = self.authors.get_authors(&author_ids).await?;

        Ok(comments
            .into_iter()
            .map(|comment| {
                let author = authors.get(&comment.author_id).cloned();
                CommentView { comment, author }
            })
            .collect())
    }
}
