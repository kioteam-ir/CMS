pub mod domain;
pub mod http;
pub mod memory;
pub mod ports;
pub mod service;

use cms_core::ModuleInfo;

pub use domain::{Comment, CommentView, CreateCommentInput, LikeStatus, UpdateCommentInput};
pub use http::{AdminEngagementApiDoc, FrontEngagementApiDoc, admin_router, front_router};
pub use memory::{InMemoryCommentRepository, InMemoryLikeRepository};
pub use ports::{CommentRepository, LikeRepository, PostExistenceChecker};
pub use service::EngagementService;

pub const MODULE_INFO: ModuleInfo = ModuleInfo {
    name: "engagement",
    version: env!("CARGO_PKG_VERSION"),
    description: "User likes and comments on blog posts",
};
