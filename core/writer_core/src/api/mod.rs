//! Stable Core API layer for platform bindings.
//!
//! This module is the reusable boundary for UniFFI, Linux bindings, and future
//! platform frontends. It wraps the internal facade and exposes stable DTOs and
//! API errors without depending on any platform UI or binding implementation.

pub mod bootstrap;
pub mod chapter_api;
mod chapter_proof_save;
pub mod diagnostics_api;
pub mod envelope;
pub mod error;
pub mod secure_storage_bridge;
pub mod service;
pub mod settings_api;
pub mod sync_api;
pub mod types;
/// Issue #1077：线路契约 Schema 导出，仅在宿主机生成器 feature 下编译。
#[cfg(feature = "wire-schema")]
pub mod wire_schema;

pub use bootstrap::*;
pub use chapter_api::MoveChapterOutcome;
pub use diagnostics_api::*;
pub use envelope::{ChangedEntityDto, ResultEnvelope};
pub use error::WriterError;
pub use secure_storage_bridge::*;
pub use service::WriterCoreApi;
pub use types::*;
