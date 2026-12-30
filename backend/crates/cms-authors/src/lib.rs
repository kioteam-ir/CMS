pub mod domain;
pub mod http;
pub mod memory;
pub mod ports;
pub mod service;

use cms_core::ModuleInfo;

pub use domain::{AuthorProfile, UpsertAuthorInput};
pub use http::{AdminAuthorsApiDoc, FrontAuthorsApiDoc, admin_router, front_router};
pub use memory::InMemoryAuthorRepository;
pub use ports::AuthorRepository;
pub use service::AuthorService;

pub const MODULE_INFO: ModuleInfo = ModuleInfo {
    name: "authors",
    version: env!("CARGO_PKG_VERSION"),
    description: "Author profiles and public author display metadata",
};
