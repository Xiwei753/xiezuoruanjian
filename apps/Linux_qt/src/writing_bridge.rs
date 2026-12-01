// =============================================================================
// writing_bridge.rs — 写作与编辑器数据桥接层
// =============================================================================
//
// 引用了什么：
// - writer_core::api::error::WriterError：核心统一业务错误。
// - writer_core::api::WriterCoreApi：核心库主业务 API。
//
// 干什么的：
// - 负责编辑器界面底层与核心写作 API 的桥接。
// - 封装章节内容安全保存语义（支持allow_empty_overwrite校验）、清空正文内容（clear_chapter_content）的核心实现。
// - 上报平台端已测量完成的前台写作时长。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/editor_backend.rs 引用，作为主写作编辑器的后端状态控制器与统计源。
// =============================================================================

//! # 写作桥接函数（Linux_qt UI 层 - Backend Adapter）
//!
//! 将 WriterCoreApi 的写作 API 包装为兼容 DTO，供 AppBackend 转为 QML 对象。

use writer_core::api::error::WriterError;
use writer_core::api::WriterCoreApi;

/// Issue #981：上报一段平台端已用单调时钟测量完成的前台写作时长。
///
/// 平台只提供会话、时间范围和章节事实；设备身份、平台归类和本地日期由 Core
/// 补齐并按 `event_id` 幂等落盘。
pub fn record_writing_activity_segment(
    api: &WriterCoreApi,
    input: writer_core::api::WritingActivitySegmentInputDto,
) -> Result<(), WriterError> {
    api.record_writing_activity_segment(input)
        .map_err(WriterError::from)
}
