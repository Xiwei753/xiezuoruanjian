//! 首页/应用态与章节定位的线路 DTO。
//!
//! Issue #1077：这些响应结构原先私有地定义在 `ffi/app_state_ops.rs`，只在
//! harmony-ffi feature 下可见。现在移到公共 DTO 层，让宿主机 Schema 导出与
//! ArkTS 生成器共享同一份定义。

use super::{ProjectSummaryDto, RecentEditDto};

/// 首页/应用态聚合 DTO。
///
/// 只组合已有的 canonical DTO（`ProjectSummaryDto` / `RecentEditDto`），
/// 不在 FFI 手写字段映射。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppStateSummaryDto {
    pub projects: Vec<ProjectSummaryDto>,
    /// 首页契约 singular — 只输出最近一次编辑（nullable）。
    pub recent_edit: Option<RecentEditDto>,
}

/// 章节所在位置（project / volume）解析结果。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterLocationDto {
    pub project_id: String,
    pub volume_id: String,
    pub chapter_id: String,
}

/// 卷所在作品解析结果。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeLocationDto {
    pub project_id: String,
    pub volume_id: String,
}
