use chrono::{DateTime, Utc};
use cms_core::{AuthorSummary, CoreError, CoreResult, ExternalUserId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const MAX_DISPLAY_NAME_LEN: usize = 120;
const MAX_BIO_LEN: usize = 1000;

/// Public-facing profile of a content author, keyed by the host application's user ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AuthorProfile {
    pub user_id: ExternalUserId,
    pub display_name: String,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub website_url: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl From<AuthorProfile> for AuthorSummary {
    fn from(profile: AuthorProfile) -> Self {
        Self {
            user_id: profile.user_id,
            display_name: profile.display_name,
            bio: profile.bio,
            avatar_url: profile.avatar_url,
        }
    }
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpsertAuthorInput {
    pub display_name: String,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub website_url: Option<String>,
}

impl UpsertAuthorInput {
    pub fn validate_and_normalize(self) -> CoreResult<Self> {
        let display_name = self.display_name.trim().to_owned();
        if display_name.is_empty() || display_name.chars().count() > MAX_DISPLAY_NAME_LEN {
            return Err(CoreError::Validation(format!(
                "display_name must be between 1 and {MAX_DISPLAY_NAME_LEN} characters"
            )));
        }

        let bio = normalize_opt(self.bio);
        if let Some(ref b) = bio
            && b.chars().count() > MAX_BIO_LEN
        {
            return Err(CoreError::Validation(format!(
                "bio must be at most {MAX_BIO_LEN} characters"
            )));
        }

        Ok(Self {
            display_name,
            bio,
            avatar_url: normalize_opt(self.avatar_url),
            website_url: normalize_opt(self.website_url),
        })
    }
}

fn normalize_opt(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}
