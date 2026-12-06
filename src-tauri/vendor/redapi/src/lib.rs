//! RedAPI 的 Rust 客户端。
//!
//! 对接 RTLauncher：`src-tauri/Cargo.toml` 里加
//! ```toml
//! redapi = { path = "../vendor/redapi", default-features = false }
//! ```
//! 然后在 Tauri command 里 `Client::local()` 直接用。

pub mod client;
pub mod error;
pub mod models;

pub use client::{Client, ClientBuilder, ItemQuery, Progress, WikiQuery};
pub use error::{Error, Result};
pub use models::{Category, Dim, Health, Item, Page, SourceInfo, SourceLoc, Stats, WikiArticle};

/// 版本号，和 RedAPI 服务端对齐
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
