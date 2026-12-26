//! # Windows 原生客户端（WinUI 3）平台适配层
//!
//! 复用 `writer-platform-windows` 的 Windows 目录、配置存储、安全存储、
//! 网络探测和同步传输实现，并把 `writer_core::ffi` 的 C ABI 组装进
//! `sujian_core.dll`，供 `apps/windows/winui/Sujian.Core` 通过 P/Invoke 调用。
//!
//! 依赖方向：
//!
//! ```text
//! WinUI 3 (C#) → Sujian.Core → sujian_core.dll → writer_core::ffi + writer-platform-windows
//! ```
//!
//! 与 Harmony 相同，复杂数据通过 JSON ResultEnvelope
//! （`{success,data}` / `{success:false,errorCode,userMessage}`）传递；
//! 返回的 C 字符串由调用方用 `writer_core_free_string` 释放。

// 逐模块 re-export C-ABI 入口：既是符号引用（把各目标文件拉进 cdylib 并导出），
// 也是 Sujian.Core 可调用的 `writer_core_*` 函数清单。
#[allow(unused_imports)]
pub use writer_core::ffi::{
    annotation_ops::*, app_state_ops::*, correction_ops::*, editor_conflict::*,
    editor_session_ops::*, handdrawn_ops::*, handwriting_ops::*, project_ops::*, search_ops::*,
    settings_ops::*, starmap_ops::*, sync_ops::*, writing_stats_ops::*,
};
#[allow(unused_imports)]
pub use writer_core::ffi::{
    writer_core_free_string, writer_core_get_last_error, writer_core_get_load_status,
    writer_core_init, writer_core_update_network_state,
};

mod init;
pub use init::*;
