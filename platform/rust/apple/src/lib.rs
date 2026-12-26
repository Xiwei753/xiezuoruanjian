//! # Apple 平台适配层
//!
//! 组装 macOS、iOS 与 iPadOS 共用的最终静态库/动态库：包含通用核心、
//! UniFFI 元数据和 Apple 平台服务注册。
//!
//! ## 依赖方向
//!
//! ```text
//! SwiftUI → WriterCore（UniFFI Swift 绑定）→ writer-platform-apple → writer_uniffi → writer_core
//! ```
//!
//! 应用数据目录、设备标识与 Keychain 安全存储由 Swift 侧采集并通过
//! `open_app_service_with_secure_storage` 注入；本 crate 只注册配置存储与
//! 同步 HTTP 传输工厂。
//!
//! 构建入口见 `tools/apple/build_core.sh`；产物为 `WriterCore.xcframework`。

// 确保 writer_uniffi 被链接进最终库，保留 UniFFI 导出符号。
#[allow(unused_imports)]
use writer_uniffi::WriterAppService;

mod handdrawn;
mod services;
#[path = "../../shared/transport.rs"]
mod transport;

pub use services::*;
#[cfg(feature = "github-api")]
pub use transport::*;
