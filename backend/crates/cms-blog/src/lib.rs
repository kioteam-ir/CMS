pub mod domain;
pub mod http;
pub mod memory;
pub mod ports;
pub mod service;

use cms_core::ModuleInfo;

pub use domain::{CreatePostInput, Post, PostFilter, PostStatus, PostView, UpdatePostInput};
pub use http::{AdminBlogApiDoc, FrontBlogApiDoc, admin_router, front_router};
pub use memory::InMemoryPostRepository;
pub use ports::PostRepository;
pub use service::BlogService;

pub const MODULE_INFO: ModuleInfo = ModuleInfo {
    name: "blog",
    version: env!("CARGO_PKG_VERSION"),
    description: "Blog posts, public reading, and admin CRUD/editing",
};
