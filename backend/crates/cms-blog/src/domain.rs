use chrono::{DateTime, Utc};
use cms_core::{AuthorSummary, CoreError, CoreResult, ExternalUserId, PostId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const MAX_TITLE_LEN: usize = 200;
const MAX_SLUG_LEN: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Post {
    pub id: PostId,
    pub slug: String,
    pub title: String,
    pub summary: Option<String>,
    pub body: String,
    pub author_id: ExternalUserId,
    pub status: PostStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

/// Public or admin representation of a post enriched with author display metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PostView {
    #[serde(flatten)]
    pub post: Post,
    pub author: Option<AuthorSummary>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreatePostInput {
    pub title: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    pub body: String,
    #[serde(default)]
    pub status: Option<PostStatus>,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
pub struct UpdatePostInput {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub status: Option<PostStatus>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PostFilter {
    #[serde(default)]
    pub status: Option<PostStatus>,
    #[serde(default)]
    pub author_id: Option<ExternalUserId>,
}

pub fn validate_title(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_LEN {
        return Err(CoreError::Validation(format!(
            "title must be between 1 and {MAX_TITLE_LEN} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

pub fn validate_body(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Validation("body must not be empty".into()));
    }
    Ok(trimmed.to_owned())
}

pub fn normalize_summary(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Normalizes a user-supplied slug or derives a URL-safe slug from a title.
pub fn normalize_slug(raw: &str) -> CoreResult<String> {
    let mut slug = String::new();
    let mut last_was_dash = false;

    for ch in raw.trim().chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                slug.push(lower);
            }
            last_was_dash = false;
        } else if !slug.is_empty() && !last_was_dash {
            slug.push('-');
            last_was_dash = true;
        }
    }

    let cleaned = slug.trim_matches('-').to_owned();
    if cleaned.is_empty() || cleaned.chars().count() > MAX_SLUG_LEN {
        return Err(CoreError::Validation(format!(
            "slug must be between 1 and {MAX_SLUG_LEN} characters"
        )));
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ascii_and_unicode_slugs() {
        assert_eq!(
            normalize_slug("  Hello, Modular Rust CMS! ").unwrap(),
            "hello-modular-rust-cms"
        );
        assert_eq!(
            normalize_slug("معماری ماژولار راست").unwrap(),
            "معماری-ماژولار-راست"
        );
    }
}
