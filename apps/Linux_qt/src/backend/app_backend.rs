// =============================================================================
// app_backend.rs — Linux_qt 客户端全局底层状态与公共桥接后端
// =============================================================================
//
// 引用了什么：
// - qmetaobject：提供 Qt JSON 对象（QJsonArray）与常规 QObject 属性机制。
// - rfd::FileDialog：调用桌面系统原生文件选择对话框（如新建/打开工作区）。
// - writer_core::api::WriterCoreApi：核心库对外的统一 API 入口。
// - crate::*：引入 starmap_bridge 以调用各领域的桥接函数。
//
// 干什么的：
// - 定义主后端 AppBackend 结构体，维护工作区路径、调试日志级别、临时剪贴板交互等全局性跨模块属性。
// - 封装并对外提供 debug_log_static 等静态日志收集入口，规范化地将运行时关键链路节点记录到磁盘和控制台。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/mod.rs 引用，作为核心底层状态容器，被 AppRef (Rc<RefCell<AppBackend>>) 共享至各个分域后端。
// - 被 apps/Linux_qt/src/main.rs 注册为 QML 内命名空间 "SujianApp" 下的 "AppBackend"。
// =============================================================================

use cpp::cpp;
use cxx_qt::CxxQtType;

use qmetaobject::{QJsonArray, QJsonObject, QString};
use rfd::FileDialog;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::platform::linux_qt::desktop_settings;
use writer_core::api::WriterCoreApi;
// Issue #729：同步取消令牌 + workspace generation 用于切工作区后旧同步回调身份隔离。
use std::sync::Arc;
use writer_core::sync::SyncCancellationToken;

use crate::starmap_bridge;

// 这些 JSON 工具由 app_backend 的子模块（editor_backend / chapter_operations /
// writing_stats 等）通过 `use super::*` 消费，导入放在父模块统一提供。
use super::json_utils::{
    bridge_error_object, bridge_success_object, qjson_object_from_json, serde_to_qjson_object,
};

cpp! {{
    #include <QtGlobal>
}}

/// 调试级别，与 `log` crate level 映射：
/// Error=1→log::Error, Warn=2→log::Warn, Info=3→log::Info, Debug=4→log::Debug, Trace=5→log::Trace
#[derive(PartialEq, PartialOrd, Clone, Copy, Debug)]
enum DebugLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl DebugLevel {
    fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "error" => DebugLevel::Error,
            "warn" => DebugLevel::Warn,
            "info" => DebugLevel::Info,
            "debug" => DebugLevel::Debug,
            "trace" => DebugLevel::Trace,
            _ => DebugLevel::Info,
        }
    }
}

/// 调试配置。`all_modules=true` 时忽略 `modules` 集合，输出所有模块日志。
struct DebugConfig {
    enabled: bool,
    qml_enabled: bool,
    modules: HashSet<String>,
    all_modules: bool,
    level: DebugLevel,
}

/// 全局调试配置，使用 OnceLock 保证只初始化一次。
/// 选择 OnceLock 而非 LazyLock/OnceCell：标准库稳定、无需额外依赖。
static DEBUG_CONFIG: OnceLock<DebugConfig> = OnceLock::new();

static LINUX_SYNC_TRANSPORT_FACTORY: OnceLock<writer_platform_api::SyncTransportFactory> =
    OnceLock::new();
static LINUX_SECURE_STORAGE: OnceLock<std::sync::Arc<dyn writer_platform_api::SecureStorage>> =
    OnceLock::new();
static DESKTOP_PLATFORM_INIT: OnceLock<writer_platform_api::PlatformInit> = OnceLock::new();

pub fn set_linux_sync_transport_factory(factory: writer_platform_api::SyncTransportFactory) {
    LINUX_SYNC_TRANSPORT_FACTORY.set(factory).ok();
}

pub fn set_linux_secure_storage(storage: std::sync::Arc<dyn writer_platform_api::SecureStorage>) {
    LINUX_SECURE_STORAGE.set(storage).ok();
}

pub fn set_desktop_platform_init(init: writer_platform_api::PlatformInit) {
    DESKTOP_PLATFORM_INIT.set(init).ok();
}

pub(crate) fn current_network_state() -> writer_platform_api::NetworkState {
    writer_platform_linux::get_cached_network_state()
}

pub(crate) fn create_core_api(
    app_data_root: &str,
    projects_root: &str,
) -> std::result::Result<WriterCoreApi, writer_core::api::WriterError> {
    let sync_transport = LINUX_SYNC_TRANSPORT_FACTORY.get().cloned();
    let secure_storage = LINUX_SECURE_STORAGE.get().cloned();
    if let Some(init) = DESKTOP_PLATFORM_INIT.get() {
        writer_core::api::bootstrap::bootstrap_core_api_with_init(
            app_data_root,
            projects_root,
            sync_transport,
            secure_storage,
            init,
        )
    } else {
        writer_core::api::bootstrap::bootstrap_core_api(
            app_data_root,
            projects_root,
            sync_transport,
            secure_storage,
        )
    }
}

/// bootstrap workspace 并返回 (WriterCoreApi, GitRepoLayout)。
///
/// 只在打开/切换 workspace 时调用一次。返回的 layout 供保存到
/// AppBackend.current_workspace_git_layout，后续普通 core_api() getter
/// 和后台同步线程用此 layout 构造 API，不再重新 bootstrap。
///
/// 此处通过 `with_layout_core_api_with_init_persistent` 执行一次完整的
/// 持久化身份纠正，热路径 `with_layout_core_api` 只做纯内存注入。
pub(crate) fn create_core_api_with_layout(
    app_data_root: &str,
    projects_root: &str,
) -> std::result::Result<
    (
        WriterCoreApi,
        writer_core::storage::git_repo_layout::GitRepoLayout,
    ),
    writer_core::api::WriterError,
> {
    let layout =
        writer_core::api::bootstrap::bootstrap_workspace(std::path::Path::new(app_data_root))?;
    let sync_transport = LINUX_SYNC_TRANSPORT_FACTORY.get().cloned();
    let secure_storage = LINUX_SECURE_STORAGE.get().cloned();
    let api = if let Some(init) = DESKTOP_PLATFORM_INIT.get() {
        writer_core::api::bootstrap::with_layout_core_api_with_init_persistent(
            app_data_root,
            projects_root,
            &layout,
            sync_transport,
            secure_storage,
            init,
        )
    } else {
        writer_core::api::bootstrap::with_layout_core_api(
            app_data_root,
            projects_root,
            &layout,
            sync_transport,
            secure_storage,
        )
    };
    Ok((api, layout))
}

/// 用已保存的 GitRepoLayout 构造 WriterCoreApi，不执行 bootstrap。
///
/// 供普通 core_api() getter 使用：不再每次调用都 ensure .git + recover journal，
/// 只用打开 workspace 时已经确定的 layout 快照构造 API。
pub(crate) fn with_layout_core_api(
    app_data_root: &str,
    projects_root: &str,
    layout: &writer_core::storage::git_repo_layout::GitRepoLayout,
) -> WriterCoreApi {
    let sync_transport = LINUX_SYNC_TRANSPORT_FACTORY.get().cloned();
    let secure_storage = LINUX_SECURE_STORAGE.get().cloned();
    if let Some(init) = DESKTOP_PLATFORM_INIT.get() {
        writer_core::api::bootstrap::with_layout_core_api_with_init(
            app_data_root,
            projects_root,
            layout,
            sync_transport,
            secure_storage,
            init,
        )
    } else {
        writer_core::api::bootstrap::with_layout_core_api(
            app_data_root,
            projects_root,
            layout,
            sync_transport,
            secure_storage,
        )
    }
}

fn get_debug_config() -> &'static DebugConfig {
    DEBUG_CONFIG.get_or_init(|| {
        let enabled = std::env::var("WRITER_DEBUG")
            .map(|v| v == "1")
            .unwrap_or(false);
        let qml_enabled = std::env::var("WRITER_DEBUG_QML")
            .map(|v| v == "1")
            .unwrap_or(false);
        let modules_env = std::env::var("WRITER_DEBUG_MODULES").unwrap_or_default();
        let level_env = std::env::var("WRITER_DEBUG_LEVEL").unwrap_or_else(|_| "info".to_string());
        let level = DebugLevel::from_str(&level_env);
        let mut modules = HashSet::new();
        let mut all_modules = false;
        if modules_env.eq_ignore_ascii_case("all") {
            all_modules = true;
        } else {
            for m in modules_env.split(',') {
                let trimmed = m.trim().to_lowercase();
                if !trimmed.is_empty() {
                    if trimmed == "all" {
                        all_modules = true;
                    } else {
                        modules.insert(trimmed);
                    }
                }
            }
        }
        DebugConfig {
            enabled,
            qml_enabled,
            modules,
            all_modules,
            level,
        }
    })
}

/// 检测是否为空内容覆盖阻止错误。业务场景：IME 异常清空正文时，
/// Core 拒绝空内容覆盖以防止用户数据丢失。
fn is_empty_overwrite_blocked(error: &writer_core::api::error::WriterError) -> bool {
    matches!(
        error,
        writer_core::api::error::WriterError::EmptyOverwriteBlocked { .. }
    )
}

fn blocked_empty_overwrite_user_message() -> &'static str {
    "已阻止空内容覆盖，原章节内容已保留"
}

fn blocked_empty_overwrite_error_code() -> &'static str {
    "EMPTY_OVERWRITE_BLOCKED"
}

fn debug_module_enabled(module: &str) -> bool {
    let cfg = get_debug_config();
    if !cfg.enabled {
        return false;
    }
    if cfg.all_modules {
        return true;
    }
    cfg.modules.contains(&module.to_lowercase())
}

fn debug_level_enabled(module: &str, level: DebugLevel) -> bool {
    if !debug_module_enabled(module) {
        return false;
    }
    level <= get_debug_config().level
}

/// Issue #707 评论 5723616999: 改 `pub` 让 bin (main.rs) 能访问。
pub fn debug_log_static(module: &str, event: &str, message: &str) {
    if debug_level_enabled(module, DebugLevel::Info) {
        println!(
            "[SujianDebug][static][module={}][event={}] {}",
            module, event, message
        );
    }
    // 文件日志由 writer_diagnostics 接管（log::* 已被 writer_diagnostics logger 接管）。
    log::info!(target: module, "{}: {}", event, message);
}

/// Issue #707 评论 5723616999: 改 `pub` 让 bin (main.rs) 能访问。
pub fn debug_warn_static(module: &str, event: &str, message: &str) {
    if debug_level_enabled(module, DebugLevel::Warn) {
        eprintln!(
            "[SujianDebug][WARN][static][module={}][event={}] {}",
            module, event, message
        );
    }
    // WARN 级别文件日志由 writer_diagnostics 接管。
    log::warn!(target: module, "{}: {}", event, message);
}

/// Issue #707 评论 5723616999: 改 `pub` 让 bin (main.rs) 能访问。
pub fn debug_error_static(module: &str, event: &str, message: &str) {
    if debug_level_enabled(module, DebugLevel::Error) {
        eprintln!(
            "[SujianDebug][ERROR][static][module={}][event={}] {}",
            module, event, message
        );
    }
    // ERROR 级别文件日志由 writer_diagnostics 接管。
    log::error!(target: module, "{}: {}", event, message);
}

/// 记录带 origin 的结构化诊断事件 — Issue #670 评论 5651060802 第 7 节。
///
/// 与 `debug_log_static` 不同，本函数允许调用点显式传入 `origin`
/// （User / System / App），用于主题链、导航、同步等需要区分触发源的事件。
/// 普通 `log::*` 默认 `origin=App`，不需要区分触发源的事件继续走 `debug_log_static`。
///
/// `fields` 是 `(key, value)` 对，value 会转成 JSON 字符串。
pub(crate) fn record_struct_event(
    origin: writer_diagnostics::DiagnosticOrigin,
    event: &str,
    target: &str,
    fields: &[(&str, &str)],
) {
    use std::collections::BTreeMap;
    let mut field_map = BTreeMap::new();
    for (k, v) in fields {
        field_map.insert(k.to_string(), serde_json::Value::String(v.to_string()));
    }
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: writer_diagnostics::DiagnosticLevel::Info,
        origin,
        event: event.to_string(),
        target: target.to_string(),
        message: None,
        fields: field_map,
    });
}

#[path = "system_utils.rs"]
mod system_utils;

#[derive(Default)]
pub struct AppBackend {
    current_data_root: String,
    current_projects_root: String,
    current_has_data_root: bool,
    /// 打开 workspace 时 bootstrap 得到的 GitRepoLayout 快照。
    ///
    /// 普通 core_api() getter 用此 layout 构造 WriterCoreApi，不再每次调用
    /// 都重新 bootstrap（ensure .git + recover_storage_transactions）。
    /// 后台同步线程也 clone 此 layout 快照，避免每次同步都完整 bootstrap。
    current_workspace_git_layout: Option<writer_core::storage::git_repo_layout::GitRepoLayout>,
    /// Keep the same Core reader throughout replay; the generic getter creates
    /// a new Core each time and would throw away the proof timeline every step.
    proof_reader: Option<WriterCoreApi>,
    /// Issue #843: 进程内唯一的异步统计写入器。
    /// UI 线程 enqueue，独立 worker thread 串行写盘，不阻塞输入热路径。
    /// workspace 切换时旧 writer drop（worker 自然退出），新 writer 用新 root 重建。
    /// `Option<StatsWriterHandle>` 的 `Default` 是 `None`，满足 `#[derive(Default)]`。
    pub(crate) stats_writer: Option<crate::backend::stats_writer::StatsWriterHandle>,
    /// Issue #981：前台写作计时状态机。时长用 `Instant` 单调时钟测量；
    /// 只有窗口前台且正文页可交互时才会产生切片。
    writing_session: std::sync::Mutex<
        crate::backend::app_backend::editor_backend::writing_stats::LinuxWritingSession,
    >,
    /// Issue #982：全局搜索 worker。搜索索引只存在于该 worker 持有的 Core 实例中，
    /// 普通 core_api() getter 每次新建 API（索引为空），不能用于搜索。
    search_bridge: Arc<crate::backend::search_backend::SearchBridge>,
    /// Issue #729：workspace 身份 generation。每次成功打开工作区或重置工作区时递增。
    /// 同步线程启动时捕获此值，回调时校验是否仍等于当前 generation，
    /// 不相等说明工作区已切换，旧同步结果必须丢弃，避免污染新工作区状态。
    /// 用 `wrapping_add` 递增，避免溢出 panic。
    current_workspace_generation: u64,
    /// Issue #729：当前同步操作的取消令牌。由平台层持有，切工作区时调用 `cancel()`
    /// 标记旧同步已取消。`Option` + `take()` 在 reset_workspace_state 中消费。
    /// `Arc<SyncCancellationToken>` 是 `Send + Sync`（由 `Arc` 自动推导），可在线程间共享。
    current_sync_cancel_token: Option<Arc<SyncCancellationToken>>,
    current_save_status: String,
    current_word_count: i32,
    current_error_message: String,

    selected_project_id: Option<String>,
    selected_volume_id: Option<String>,
    selected_chapter_id: Option<String>,

    cached_tree: QJsonArray,
    /// Issue #765：cached_tree 的 serde_json::Value 镜像，由 reload_tree() 在构建
    /// QJsonArray 的同时并行构建。供 appState/tree model 的纯转换路径使用，
    /// 避免每次读 appState 都重新做一遍全量 Core 树扫描。
    /// qmetaobject 0.2.10 的 QJsonArray 在 Rust 侧没有可靠的遍历 API，
    /// 因此在 reload_tree() 遍历 Core 数据时同步构建这份 serde 镜像。
    pub(crate) cached_tree_json: serde_json::Value,
    /// Issue #1073：最近一次树刷新失败的真实 (messageKey, rawError)。读取入口
    /// 必须返回失败 envelope，不能让 QML 把空/残缺树当成功快照。
    last_tree_error: Option<(String, String)>,

    current_sync_enabled: bool,
    current_sync_backend_type: String,
    current_sync_remote_url: String,
    current_sync_branch: String,
    current_sync_auto_sync: bool,
    current_sync_interval: u32,
    current_sync_username: String,
    current_sync_token: String,
    current_sync_requires_token: bool,
    current_sync_operation_state: String,
    /// 本轮同步真正变化的章节正文回执（JSON 数组），供 QML 逐章协调编辑器。
    current_sync_chapter_changes_json: String,
    /// 当前同步操作的唯一 ID（由 Core 分配），用于跟踪操作生命周期
    current_sync_operation_id: String,
    /// 最近一次真正进入 Core 同步执行的 operation ID；用于区分 Qt 前置失败与 Core 报告。
    current_sync_core_attempt_operation_id: String,
    /// 当前同步操作类型（如 "full_sync"、"lww_sync"、"git_sync"）
    current_sync_operation_kind: String,
    current_sync_source: String,
    current_sync_status: String,
    current_sync_in_progress: bool,
    /// 同步进度共享状态 — 后台线程写 target 进度，诊断导出时主线程读。
    /// `None` 表示当前无同步在进行。`SyncProgressSink` 是 `Clone`（廉价 Arc）且
    /// `Send + Sync`，可安全跨线程共享（后台线程持有 clone 写，主线程读 snapshot）。
    current_sync_progress: Option<writer_core::sync::SyncProgressSink>,
    /// 手动同步 pending 标志。当手动同步请求到来时正在运行自动同步，
    /// 设为 true 排队等待当前同步完成后再执行一次 manual sync。
    /// 连续点击只保留一次 pending，不堆无限队列。
    manual_sync_pending: bool,
    /// 被 single-flight 合并后的那次手动同步使用的 ID；使排队反馈与最终结果相关联。
    manual_sync_pending_operation_id: Option<String>,
    manual_sync_pending_source: String,
    /// 当前进程启动后是否收到过手动同步请求。用于区分诊断包中的持久历史
    /// 与本次启动实际触发的操作；不从 FullSyncState 的历史状态推断。
    manual_sync_request_seen_this_startup: bool,
    last_manual_sync_request_id: String,
    last_manual_sync_request_source: String,
    last_manual_sync_request_at: i64,
    last_manual_sync_request_status: String,
    current_last_sync_time: i64,
    /// Issue #983：最近一次真正进入执行（通过前置检查、开始跑 Core 同步）的时间。
    /// 自动调度以它和 Core `last_attempt_time` 的最大值判断到期，避免失败后每 30 秒重复上传。
    last_actual_sync_started_at: i64,
    /// Issue #983：自动调度最近一次判定时间、结论和未启动原因。
    last_auto_sync_decision_at: i64,
    last_auto_sync_due: bool,
    last_auto_sync_skip_reason: String,
    /// Issue #983：最近一次自动调度实际发起的时间和 operation ID。
    last_auto_sync_dispatch_at: i64,
    last_auto_sync_operation_id: String,
    /// Issue #983：自动启动在通过到期检查后仍失败的时间/原因，用于推迟下一轮。
    last_auto_sync_failure_at: i64,
    last_auto_sync_failure_reason: String,
    /// Issue #1073：Core 一轮同步的最终业务终态（与自动调度是否启动成功分开）。
    /// 诊断导出据此区分 `partial_conflict` 等 Core 结果和 `start_rejected` 等调度失败。
    last_core_sync_outcome_at: i64,
    last_core_sync_outcome_status: String,
    last_core_sync_outcome_operation_id: String,
    /// Issue #1058：当前工作区是否有待处理的交接请求（同步运行中收到了 startup/handoff）。
    /// 旧任务结束后由 QML 在 sync_action_completed 里取出，重新走保存屏障再发起；
    /// 工作区重置时清除。
    pending_handoff: bool,
    /// Issue #1058：最近一次自动调度使用的触发原因（timer / startup / handoff）。
    /// 只用于启动日志，不参与到期判断。
    last_auto_sync_trigger: String,

    current_system_color_scheme: String,
    pub current_ai_enabled: bool,
    pub current_setting_desktop_sidebar_width: f64,
    pub current_setting_desktop_tool_pane_width: f64,
    pub current_setting_desktop_editor_width: f64,
    /// Issue #1014：页面级栏宽 / 折叠状态是 Qt 平台本地布局事实来源。
    pub current_desktop_layout: desktop_settings::DesktopSettings,
    current_setting_font_size: f32,
    current_setting_line_spacing: f32,
    current_setting_auto_save_enabled: bool,
    current_setting_auto_save_delay_ms: u32,
    current_setting_auto_indent_enabled: bool,
    current_setting_auto_indent_width: f32,
    // Issue #705: current_setting_theme_mode 已删除。运行时只认
    // current_setting_appearance_mode,不再有第二套主题状态字段。
    current_setting_appearance_mode: String,
    current_setting_selected_builtin_theme_id: String,
    current_setting_typing_animation_enabled: bool,
    current_setting_smooth_cursor_enabled: bool,
    current_setting_typing_animation_duration_ms: u32,
    current_setting_smooth_cursor_duration_ms: u32,
    /// Issue #756: 协同动画显式模式开关。默认与 Core 一致（true）。
    pub(crate) current_setting_coordinated_text_cursor_animation_enabled: bool,
    pub(crate) current_system_is_dark: bool,
    // alpha 阶段 diagnostics 默认 true（与 core settings 和 diagnostics 全局 AtomicBool 对齐）
}

impl AppBackend {
    /// 同步读取统计页 Explorer 的最近一次成功快照缓存。
    ///
    /// 只读当前 workspace 的 stats writer 内存缓存，不触发 Core 查询、不读盘；
    /// 返回 `None` 表示尚无缓存或当前未打开工作区。workspace / data root 切换时
    /// stats writer 会先关闭再重建，旧缓存随 handle 一起释放。
    pub(crate) fn cached_writing_stats_explorer(
        &self,
        preset: &str,
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Option<String> {
        let writer = self.stats_writer.as_ref()?;
        writer.cached_stats_explorer(preset, start_date, end_date)
    }

    /// 记录统一手动同步入口收到的点击，即使后续保存屏障失败也保留本轮证据。
    pub(crate) fn record_manual_sync_request(&mut self, source: &str, request_id: &str) {
        self.manual_sync_request_seen_this_startup = true;
        self.last_manual_sync_request_id = request_id.to_string();
        self.last_manual_sync_request_source = source.to_string();
        self.last_manual_sync_request_at = Self::now_epoch_seconds();
        self.last_manual_sync_request_status = "requested".to_string();
    }

    /// 手动请求完成前置保存并进入后端后，更新导出摘要里的请求阶段。
    pub(crate) fn update_manual_sync_request_status(&mut self, request_id: &str, status: &str) {
        if self.last_manual_sync_request_id == request_id {
            self.last_manual_sync_request_status = status.to_string();
        }
    }

    /// 本轮手动同步请求摘要：把“本次请求”与 Core 持久化的历史结果分开显示。
    pub(crate) fn last_manual_sync_request_json(&self) -> String {
        serde_json::json!({
            "seen": self.manual_sync_request_seen_this_startup,
            "requestId": self.last_manual_sync_request_id,
            "source": self.last_manual_sync_request_source,
            "requestedAt": self.last_manual_sync_request_at,
            "status": self.last_manual_sync_request_status,
        })
        .to_string()
    }

    /// 将 AppBackend 当前状态同步到 DomainSnapshot。
    ///
    /// 调用时机：QML 属性变更后、同步操作完成后等需要刷新 QML 绑定的场景。
    /// 线程安全：仅在 GUI 线程调用，DomainSnapshot 使用 Rc<RefCell> 非线程安全。
    pub(crate) fn update_snapshot(
        &self,
        snapshot: &std::rc::Rc<std::cell::RefCell<super::DomainSnapshot>>,
    ) {
        let mut s = snapshot.borrow_mut();
        s.save_status = self.current_save_status.clone();
        s.word_count = self.current_word_count;
        s.error_message = self.current_error_message.clone();
        s.setting_font_size = self.current_setting_font_size;
        s.setting_line_spacing = self.current_setting_line_spacing;
        s.setting_auto_save_enabled = self.current_setting_auto_save_enabled;
        s.setting_auto_save_delay_ms = self.current_setting_auto_save_delay_ms;
        s.setting_auto_indent_enabled = self.current_setting_auto_indent_enabled;
        s.setting_auto_indent_width = self.current_setting_auto_indent_width;
        s.setting_smooth_cursor_enabled = self.current_setting_smooth_cursor_enabled;
        s.setting_typing_animation_enabled = self.current_setting_typing_animation_enabled;
        s.setting_smooth_cursor_duration_ms = self.current_setting_smooth_cursor_duration_ms;
        s.setting_typing_animation_duration_ms = self.current_setting_typing_animation_duration_ms;
        // Issue #756: 同步协同动画显式模式开关到 snapshot。
        s.setting_coordinated_text_cursor_animation_enabled =
            self.current_setting_coordinated_text_cursor_animation_enabled;
        s.has_workspace = self.current_has_data_root;
        s.sync_enabled = self.current_sync_enabled;
        s.sync_auto_sync = self.current_sync_auto_sync;
        s.sync_interval = self.current_sync_interval;
        s.has_sync_token = !self.current_sync_token.is_empty();
        s.sync_in_progress = self.current_sync_in_progress;
        s.sync_can_run = self.current_has_data_root
            && self.current_sync_enabled
            && !self.current_sync_remote_url.is_empty()
            && !self.sync_token_missing();
        s.manual_sync_pending = self.manual_sync_pending;
        s.ai_available = cfg!(feature = "ai");
        s.ai_enabled = self.current_ai_enabled;
        s.setting_desktop_sidebar_width = self.current_setting_desktop_sidebar_width;
        s.setting_desktop_tool_pane_width = self.current_setting_desktop_tool_pane_width;
        s.setting_desktop_editor_width = self.current_setting_desktop_editor_width;
        s.system_is_dark = self.current_system_is_dark;
        s.appearance_mode = self.current_setting_appearance_mode.clone();
        s.selected_builtin_theme_id = self.current_setting_selected_builtin_theme_id.clone();
        s.has_selected_chapter = self.selected_chapter_id.is_some();
    }

    pub(crate) fn search_bridge(&self) -> Arc<crate::backend::search_backend::SearchBridge> {
        Arc::clone(&self.search_bridge)
    }

    /// 从当前树快照取章节标题，供保存正文时构造增量搜索更新。
    pub(crate) fn chapter_title_from_tree(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
    ) -> Option<String> {
        self.cached_tree_json.as_array().and_then(|nodes| {
            nodes.iter().find_map(|node| {
                if node.get("type")?.as_str()? != "chapter" {
                    return None;
                }
                if node.get("id")?.as_str()? != chapter_id
                    || node.get("projectId")?.as_str()? != project_id
                    || node.get("volumeId")?.as_str()? != volume_id
                {
                    return None;
                }
                Some(node.get("title")?.as_str()?.to_string())
            })
        })
    }

    /// Issue #1016：给 Agent 运行时的真实工作区身份。只返回已打开工作区的
    /// 路径和当前选中作品；没有作品时返回 `None`，不回退到默认数据目录。
    pub(crate) fn agent_project_context(&self) -> Option<(String, String, String)> {
        if !self.current_has_data_root
            || self.current_data_root.is_empty()
            || self.current_projects_root.is_empty()
        {
            return None;
        }
        // 星图可以不绑定作品；此时项目 ID 为空，但工作区根路径仍然真实存在。
        Some((
            self.current_data_root.clone(),
            self.current_projects_root.clone(),
            self.selected_project_id.clone().unwrap_or_default(),
        ))
    }

    pub(crate) fn core_api(&self) -> Option<WriterCoreApi> {
        if self.current_has_data_root && !self.current_data_root.is_empty() {
            // 用打开 workspace 时保存的 layout 快照构造 API，不再重新 bootstrap。
            if let Some(ref layout) = self.current_workspace_git_layout {
                Some(with_layout_core_api(
                    &self.current_data_root,
                    &self.current_projects_root,
                    layout,
                ))
            } else {
                // layout 未保存（理论上不应发生，因为 internal_open_data_root 会设置）。
                // 回退到 bootstrap 以保证正确性。
                match create_core_api(&self.current_data_root, &self.current_projects_root) {
                    Ok(api) => Some(api),
                    Err(e) => {
                        log::error!(
                            "core_api: bootstrap_core_api fallback failed for {}: {}",
                            self.current_data_root,
                            e
                        );
                        None
                    }
                }
            }
        } else {
            None
        }
    }

    fn debug_qml_enabled(&self) -> bool {
        get_debug_config().qml_enabled
    }

    pub(crate) fn debug_module_enabled_qml(&self, module: &str) -> bool {
        debug_module_enabled(module)
    }

    pub(crate) fn log_qml(&self, level: &str, module: &str, event: &str, message: &str) {
        let lvl = level.to_string();
        let m = module.to_string();
        let ev = event.to_string();
        let msg = message.to_string();
        let lvl_enum = match lvl.to_lowercase().as_str() {
            "error" => DebugLevel::Error,
            "warn" => DebugLevel::Warn,
            "info" => DebugLevel::Info,
            "debug" => DebugLevel::Debug,
            "trace" => DebugLevel::Trace,
            _ => DebugLevel::Info,
        };
        if debug_level_enabled(&m, lvl_enum) {
            let ws_exists = self.current_has_data_root;
            let proj = self.selected_project_id.as_deref().unwrap_or("none");
            let vol = self.selected_volume_id.as_deref().unwrap_or("none");
            let chap = self.selected_chapter_id.as_deref().unwrap_or("none");

            let prefix = format!("[SujianDebug][qml][module={}][event={}]", m, ev);
            let state = format!(
                "[data_root_exists={}][proj={}][vol={}][chap={}]",
                ws_exists, proj, vol, chap
            );
            if lvl_enum == DebugLevel::Warn {
                eprintln!("{}[WARN]{} {}", prefix, state, msg);
            } else if lvl_enum == DebugLevel::Error {
                eprintln!("{}[ERROR]{} {}", prefix, state, msg);
            } else {
                println!("{}{} {}", prefix, state, msg);
            }
        }
        // 文件日志：由 writer_diagnostics 接管（log::* 已被 writer_diagnostics logger 接管）。
        match lvl_enum {
            DebugLevel::Error => log::error!(target: &m, "{}: {}", ev, msg),
            DebugLevel::Warn => log::warn!(target: &m, "{}: {}", ev, msg),
            DebugLevel::Info => log::info!(target: &m, "{}: {}", ev, msg),
            DebugLevel::Debug => log::debug!(target: &m, "{}: {}", ev, msg),
            DebugLevel::Trace => log::trace!(target: &m, "{}: {}", ev, msg),
        }
    }

    fn debug_log(&self, module: &str, event: &str, message: &str) {
        if debug_level_enabled(module, DebugLevel::Info) {
            let ws_exists = self.current_has_data_root;
            let proj = self.selected_project_id.as_deref().unwrap_or("none");
            let vol = self.selected_volume_id.as_deref().unwrap_or("none");
            let chap = self.selected_chapter_id.as_deref().unwrap_or("none");
            println!(
                "[SujianDebug][module={}][event={}][data_root_exists={}][proj={}][vol={}][chap={}] {}",
                module, event, ws_exists, proj, vol, chap, message
            );
        }
        // 文件日志由 writer_diagnostics 接管。
        log::info!(target: module, "{}: {}", event, message);
    }

    fn debug_warn(&self, module: &str, event: &str, message: &str) {
        if debug_level_enabled(module, DebugLevel::Warn) {
            let ws_exists = self.current_has_data_root;
            let proj = self.selected_project_id.as_deref().unwrap_or("none");
            let vol = self.selected_volume_id.as_deref().unwrap_or("none");
            let chap = self.selected_chapter_id.as_deref().unwrap_or("none");
            eprintln!(
                "[SujianDebug][WARN][module={}][event={}][data_root_exists={}][proj={}][vol={}][chap={}] {}",
                module, event, ws_exists, proj, vol, chap, message
            );
        }
        // WARN 级别文件日志由 writer_diagnostics 接管。
        log::warn!(target: module, "{}: {}", event, message);
    }

    pub(crate) fn debug_error(&self, module: &str, event: &str, message: &str) {
        if debug_level_enabled(module, DebugLevel::Error) {
            let ws_exists = self.current_has_data_root;
            let proj = self.selected_project_id.as_deref().unwrap_or("none");
            let vol = self.selected_volume_id.as_deref().unwrap_or("none");
            let chap = self.selected_chapter_id.as_deref().unwrap_or("none");
            eprintln!(
                "[SujianDebug][ERROR][module={}][event={}][data_root_exists={}][proj={}][vol={}][chap={}] {}",
                module, event, ws_exists, proj, vol, chap, message
            );
        }
        // ERROR 级别文件日志由 writer_diagnostics 接管。
        log::error!(target: module, "{}: {}", event, message);
    }

    fn now_epoch_seconds() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn system_color_scheme(&self) -> QString {
        self.current_system_color_scheme.clone().into()
    }

    fn set_ai_enabled(&mut self, val: bool) {
        self.current_ai_enabled = val;
    }

    /// 重新探测系统配色；QML 包装层在调用后发 `system_color_scheme_changed`。
    pub(crate) fn query_system_color_scheme(&mut self) {
        let scheme = system_utils::detect_system_theme_from_platform();
        self.current_system_color_scheme = scheme;
    }

    fn apply_window_dark_mode(&mut self, _is_dark: bool) {
        // Linux Qt/QML route uses the native Linux window manager theme.
    }

    /// Issue #692 评论 5692612221: 查询当前窗口所属屏幕的可用几何
    /// （QScreen::availableGeometry，已扣任务栏/面板等窗口管理器保留区域）。
    /// 返回紧凑 JSON: {"valid":bool,"x":int,"y":int,"width":int,"height":int}，
    /// 单位为 Qt 6 设备无关逻辑像素，与 QML 坐标空间一致。
    /// 供 main.qml applyInitialWindowSize() 做一次性初始尺寸收口，
    /// 替代旧的 window.screen.width/height - 32 猜边距方案。
    /// 仅在 GUI 线程调用；纯平台查询，转发到 platform/linux_qt 平台封装层
    /// （cpp!(unsafe) FFI 边界只允许出现在平台封装目录，见 Rust 安全守卫）。
    fn available_screen_geometry_json(&self) -> QString {
        crate::platform::linux_qt::screen_geometry::available_screen_geometry_json()
    }

    pub(crate) fn copy_text_to_clipboard_json(&self, text: &str) -> String {
        let result = system_utils::copy_text_to_clipboard_impl(text);
        result.to_json().to_string()
    }

    fn workspace_path(&self) -> QString {
        self.current_data_root.clone().into()
    }

    /// 星图微缩预览后台线程所需的只读工作区上下文。
    ///
    /// AppRef 和 AppBackend 都只能在 GUI 线程使用；后台线程只拿到 roots 与
    /// 已 bootstrap 的 GitRepoLayout 快照，再用 with_layout_core_api 新建 API。
    pub(crate) fn starmap_preview_context(
        &self,
    ) -> Option<(
        String,
        String,
        writer_core::storage::git_repo_layout::GitRepoLayout,
    )> {
        if !self.current_has_data_root || self.current_data_root.is_empty() {
            return None;
        }
        Some((
            self.current_data_root.clone(),
            self.current_projects_root.clone(),
            self.current_workspace_git_layout.clone()?,
        ))
    }

    /// 标注后台任务的工作区上下文。与星图预览共用同一条边界：GUI 线程只
    /// 复制 roots + GitRepoLayout，后台线程重新构造 WriterCoreApi。
    pub(crate) fn annotation_task_context(
        &self,
    ) -> Option<(
        String,
        String,
        writer_core::storage::git_repo_layout::GitRepoLayout,
    )> {
        self.starmap_preview_context()
    }

    /// 开章后台任务的工作区上下文。后台线程据此自建 WriterCoreApi 读章并恢复
    /// journal，不跨线程传递 AppBackend/Qt 对象。
    pub(crate) fn chapter_open_context(
        &self,
    ) -> Option<(
        String,
        String,
        writer_core::storage::git_repo_layout::GitRepoLayout,
    )> {
        self.starmap_preview_context()
    }

    // --- StarMap methods ---

    // Deprecated compatibility forwarding surface is split by domain.
}

pub(crate) mod correction_operations;
pub(crate) mod correction_queue;
#[path = "editor_backend.rs"]
pub mod editor_backend;
#[path = "project_backend.rs"]
pub mod project_backend;
#[path = "settings_backend.rs"]
pub mod settings_backend;
#[path = "starmap_backend.rs"]
pub mod starmap_backend;
#[path = "sync_backend.rs"]
pub mod sync_backend;
#[path = "workspace_backend.rs"]
pub mod workspace_backend;

pub use editor_backend::EditorBackend;
pub use project_backend::ProjectBackend;
pub use settings_backend::SettingsBackend;
pub use starmap_backend::StarMapBackend;
pub use sync_backend::{qobject as sync_backend_qobject, SyncBackendRust as SyncBackend};
pub use workspace_backend::WorkspaceBackend;

#[cfg(test)]
mod tests {

    use super::*;
    use crate::sync_bridge::SyncTaskOutcome;
    use tempfile::tempdir;

    #[test]
    fn test_create_project_success() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempdir()?;
        let ws_path = dir.path().to_str().ok_or("Invalid path")?.to_string();

        let mut backend = AppBackend::default();
        backend.current_data_root = ws_path.clone();
        backend.current_projects_root = ws_path.clone();
        backend.current_has_data_root = true;

        // Create 3 projects
        for i in 1..=3 {
            let res_json =
                backend.create_project_json(format!("Test Project {}", i).into(), "".into());
            let res: serde_json::Value = serde_json::from_str(&res_json.to_string())?;
            assert_eq!(res["success"], true);
        }

        // Check if tree size increased
        let tree_len_after = backend.cached_tree.len();
        assert!(tree_len_after >= 3);

        Ok(())
    }

    #[test]
    fn test_create_project_failure() -> Result<(), Box<dyn std::error::Error>> {
        use qmetaobject::QJsonValue;
        let mut backend = AppBackend::default();
        backend.current_data_root = "/invalid/path/that/does/not/exist".to_string();
        backend.current_projects_root = "/invalid/path/that/does/not/exist".to_string();
        backend.current_has_data_root = true;

        // Let's pretend the tree has some items
        let test_tree = serde_json::json!([
            { "id": "1", "title": "Old Project" }
        ]);

        let mut items = vec![];
        items.push(QJsonValue::from(QString::from(test_tree.to_string())));
        backend.cached_tree = QJsonArray::from(items);

        let res_json = backend.create_project_json("Test Project".into(), "".into());
        let res: serde_json::Value = serde_json::from_str(&res_json.to_string())?;

        assert_eq!(res["success"], false);
        // Ensure tree didn't wipe or change unexpectedly
        assert_eq!(backend.cached_tree.len(), 1);

        Ok(())
    }

    #[test]
    fn test_create_project_empty_title() -> Result<(), Box<dyn std::error::Error>> {
        let mut backend = AppBackend::default();
        backend.current_data_root = "/tmp".to_string();
        backend.current_projects_root = "/tmp".to_string();
        backend.current_has_data_root = true;

        let res_json = backend.create_project_json("   ".into(), "".into());
        let res: serde_json::Value = serde_json::from_str(&res_json.to_string())?;

        assert_eq!(res["success"], false);
        assert_eq!(res["errorCode"], "CORE_ERROR");
        assert_eq!(res["messageKey"], "error.empty_title");

        Ok(())
    }

    #[test]
    fn test_handle_sync_outcome_conflict_reloads_tree() {
        let mut backend = AppBackend::default();
        backend.current_has_data_root = true;

        let outcome = SyncTaskOutcome {
            operation_id: "".to_string(),
            sync_status: "conflict".to_string(),
            action_result: "Conflict".to_string(),
            chapter_changes_json: String::new(),
            workspace_generation: 0,
            data_root: "".to_string(),
        };
        backend.handle_sync_outcome(outcome, None);

        assert_eq!(backend.current_sync_status, "conflict");
    }

    #[test]
    fn test_tree_selection_reconcile_distinguishes_parent_ids_and_node_type() {
        let mut backend = AppBackend::default();
        backend.selected_project_id = Some("p".into());
        backend.selected_volume_id = Some("v".into());
        backend.selected_chapter_id = Some("c".into());
        backend.cached_tree_json = serde_json::json!([
            {"type": "project", "id": "p", "projectId": "", "volumeId": ""},
            {"type": "volume", "id": "v", "projectId": "p", "volumeId": "v"},
            {"type": "chapter", "id": "c", "projectId": "other", "volumeId": "v"},
            {"type": "chapter", "id": "c", "projectId": "p", "volumeId": "other"},
            {"type": "volume", "id": "c", "projectId": "p", "volumeId": "c"}
        ]);

        assert!(backend.reconcile_selection_after_tree_reload());
        assert_eq!(backend.selected_project_id.as_deref(), Some("p"));
        assert_eq!(backend.selected_volume_id.as_deref(), Some("v"));
        assert!(backend.selected_chapter_id.is_none());
    }

    #[test]
    fn test_handle_sync_outcome_error_does_not_clear_tree() {
        let mut backend = AppBackend::default();
        backend.current_has_data_root = true;

        let outcome = SyncTaskOutcome {
            operation_id: "".to_string(),
            sync_status: "error".to_string(),
            action_result: "Failed".to_string(),
            chapter_changes_json: String::new(),
            workspace_generation: 0,
            data_root: "".to_string(),
        };
        backend.handle_sync_outcome(outcome, None);

        assert_eq!(backend.current_sync_status, "error");
        assert_eq!(backend.current_has_data_root, true);
    }

    #[test]
    fn manual_sync_reports_missing_remote_even_without_selected_project() {
        let workspace = tempfile::tempdir().expect("tempdir creation failed");
        let mut backend = AppBackend::default();
        backend.current_has_data_root = true;
        backend.current_data_root = workspace.path().to_string_lossy().into_owned();
        backend.current_projects_root = backend.current_data_root.clone();
        backend.selected_project_id = None;

        let operation_id = backend.perform_sync(None).to_string();

        assert!(!operation_id.is_empty());
        let state: writer_core::api::SyncOperationStateDto =
            serde_json::from_str(&backend.current_sync_operation_state).unwrap();
        assert_eq!(state.operation_id, operation_id);
        assert_eq!(state.operation_kind, "sync");
        assert_eq!(state.status_code, "error");
        assert_eq!(
            state.summary_key.as_deref(),
            Some("sync.block.remote_url_missing")
        );
        assert!(!backend.current_sync_in_progress);
    }

    #[test]
    fn test_load_sync_config_reads_global_config_without_selected_project() {
        use tempfile::tempdir;
        let dir = tempdir().expect("tempdir creation failed");
        let path_str = dir.path().to_string_lossy().to_string();

        let mut backend = AppBackend::default();
        backend.current_data_root = path_str.clone();
        backend.current_projects_root = path_str.clone();
        backend.current_has_data_root = true;
        // 不设置 selected_project_id，模拟首次安装/新设备恢复
        backend.selected_project_id = None;

        backend.load_sync_config();

        // 全局配置不存在时应得到 not_configured，而非 no_workspace
        assert_eq!(backend.current_sync_status, "not_configured");
        // 分支默认值应为 main
        assert_eq!(backend.current_sync_branch, "main");
    }

    #[test]
    fn test_save_anonymous_git_config_enables_sync_without_selected_project() {
        use tempfile::tempdir;
        let dir = tempdir().expect("tempdir creation failed");
        let path_str = dir.path().to_string_lossy().to_string();

        let mut backend = AppBackend::default();
        backend.current_data_root = path_str.clone();
        backend.current_projects_root = path_str.clone();
        backend.current_has_data_root = true;
        // 不设置 selected_project_id，模拟首次安装/新设备恢复
        backend.selected_project_id = None;
        let result = backend.save_sync_config(sync_backend::SyncProfileDraft {
            url: "https://github.com/test/repo.git".to_string(),
            branch: "main".to_string(),
            username: String::new(),
            auto_sync: false,
            interval_seconds: 300,
            token: String::new(),
            remove_token: false,
        });
        // 没有选中作品也应能保存全局配置
        assert!(result);
        let snapshot = std::rc::Rc::new(std::cell::RefCell::new(
            super::super::DomainSnapshot::default(),
        ));
        backend.update_snapshot(&snapshot);
        assert!(!snapshot.borrow().has_sync_token);
        assert!(snapshot.borrow().sync_can_run);
        assert!(backend.sync_block_reason().to_string().is_empty());
    }

    // ── Issue #729：workspace generation 身份隔离测试 ──

    /// 过期 generation 的同步回调必须被丢弃，不更新同步状态。
    #[test]
    fn test_handle_sync_outcome_discards_stale_workspace_generation() {
        let mut backend = AppBackend::default();
        // 模拟同步进行中：generation=0，operation_id 已设
        backend.current_sync_operation_id = "op-stale".to_string();
        backend.current_sync_status = "syncing".to_string();
        backend.current_sync_in_progress = true;
        // current_workspace_generation 保持 default 0

        // 旧同步线程捕获的是 generation=0，但工作区已切换使 generation 变为 1。
        // 此处直接构造一个 generation=0 的 outcome 模拟「回调到达时工作区已前进」。
        // 为触发丢弃，先把 backend generation 推到 1（模拟切工作区后）。
        backend.current_workspace_generation = 1;

        let outcome = SyncTaskOutcome {
            operation_id: "op-stale".to_string(),
            sync_status: "success".to_string(),
            action_result: "OK".to_string(),
            chapter_changes_json: String::new(),
            workspace_generation: 0,
            data_root: "".to_string(),
        };
        backend.handle_sync_outcome(outcome, None);

        // 结果被丢弃：状态未被 "success" 覆盖，in_progress 未被清
        assert_eq!(
            backend.current_sync_status, "syncing",
            "过期 generation 的回调不应更新同步状态"
        );
        assert!(
            backend.current_sync_in_progress,
            "过期 generation 的回调不应清 in_progress"
        );
    }

    /// 匹配 generation 的同步回调正常接受并更新状态。
    #[test]
    fn test_handle_sync_outcome_accepts_matching_workspace_generation() {
        let mut backend = AppBackend::default();
        backend.current_sync_operation_id = "op-fresh".to_string();
        backend.current_sync_in_progress = true;
        // generation 保持 default 0

        let outcome = SyncTaskOutcome {
            operation_id: "op-fresh".to_string(),
            sync_status: "error".to_string(),
            action_result: "Failed".to_string(),
            chapter_changes_json: String::new(),
            workspace_generation: 0,
            data_root: "".to_string(),
        };
        backend.handle_sync_outcome(outcome, None);

        // 结果被接受：状态更新为 "error"，in_progress 清除
        assert_eq!(backend.current_sync_status, "error");
        assert!(!backend.current_sync_in_progress);
    }

    /// close_workspace（经 reset_workspace_state）必须取消当前同步令牌、
    /// 递增 workspace generation、清 in_progress。
    #[test]
    fn test_close_workspace_cancels_sync_token_and_increments_generation() {
        let mut backend = AppBackend::default();
        // 模拟一个正在运行的同步：创建令牌并存入 backend
        let token = Arc::new(SyncCancellationToken::new());
        let token_handle = token.clone();
        backend.current_sync_cancel_token = Some(token);
        backend.current_sync_in_progress = true;
        assert!(!token_handle.is_cancelled(), "新令牌初始未取消");

        backend.close_workspace();

        // a. 令牌被取消
        assert!(
            token_handle.is_cancelled(),
            "close_workspace 必须取消当前同步令牌"
        );
        // b. generation 递增
        assert_eq!(
            backend.current_workspace_generation, 1,
            "close_workspace 必须递增 workspace generation"
        );
        // c. in_progress 清除
        assert!(
            !backend.current_sync_in_progress,
            "close_workspace 必须清 current_sync_in_progress"
        );
        // d. 令牌被 take 掉
        assert!(
            backend.current_sync_cancel_token.is_none(),
            "close_workspace 后 current_sync_cancel_token 应为 None"
        );
    }

    /// 成功打开工作区必须递增 workspace generation。
    #[test]
    fn test_open_data_root_increments_workspace_generation() {
        let dir = tempdir().expect("tempdir creation failed");
        let path_str = dir.path().to_string_lossy().to_string();

        let mut backend = AppBackend::default();
        assert_eq!(backend.current_workspace_generation, 0, "初始 generation=0");

        backend.internal_open_data_root(&path_str);
        assert_eq!(
            backend.current_workspace_generation, 1,
            "打开工作区后 generation 应递增到 1"
        );

        // 关闭再打开应继续递增
        backend.close_workspace();
        assert_eq!(backend.current_workspace_generation, 2);

        backend.internal_open_data_root(&path_str);
        assert_eq!(backend.current_workspace_generation, 3);
    }

    /// 切工作区后，旧同步的 outcome（携带旧 generation）必须被丢弃，
    /// 不污染新工作区的同步状态。
    #[test]
    fn test_workspace_switch_discards_old_sync_outcome() {
        let dir = tempdir().expect("tempdir creation failed");
        let path_str = dir.path().to_string_lossy().to_string();

        let mut backend = AppBackend::default();
        backend.internal_open_data_root(&path_str);
        // 此时 generation=1。模拟启动了一个同步：
        backend.current_sync_operation_id = "op-old".to_string();
        backend.current_sync_in_progress = true;
        backend.current_sync_status = "syncing".to_string();
        let gen_at_sync_start = backend.current_workspace_generation; // 1

        // 用户切换工作区：close_workspace 取消旧同步并递增 generation
        backend.close_workspace();
        // reset 把 current_sync_status 设为 "no_workspace"
        assert_eq!(backend.current_sync_status, "no_workspace");
        assert_eq!(backend.current_workspace_generation, 2);

        // 旧同步线程完成，回调到达（携带启动时的旧 generation）
        let stale_outcome = SyncTaskOutcome {
            operation_id: "op-old".to_string(),
            sync_status: "success".to_string(),
            action_result: "OK".to_string(),
            chapter_changes_json: String::new(),
            workspace_generation: gen_at_sync_start, // 1，已过期
            data_root: path_str.clone(),
        };
        backend.handle_sync_outcome(stale_outcome, None);

        // 旧回调被丢弃：状态不被 "success" 覆盖，仍是 "no_workspace"
        assert_eq!(
            backend.current_sync_status, "no_workspace",
            "切工作区后旧同步回调不应污染新工作区状态"
        );
    }

    /// workspace generation 用 wrapping_add 递增，不会溢出 panic。
    #[test]
    fn test_workspace_generation_wraps_without_panic() {
        let mut backend = AppBackend::default();
        backend.current_workspace_generation = u64::MAX;

        // close_workspace 内部用 wrapping_add，不应 panic
        backend.close_workspace();
        assert_eq!(backend.current_workspace_generation, 0);
    }
}

#[cfg(test)]
mod workspace_flow_tests {
    use super::*;

    #[test]
    fn test_data_root_open_flow_updates_state() {
        use tempfile::tempdir;
        let mut app = AppBackend::default();
        assert!(!app.has_workspace());

        let dir = tempdir().expect("tempdir creation failed");
        let path_str = dir.path().to_string_lossy().to_string();

        // Test opening a data root directory
        app.internal_open_data_root(&path_str);

        assert!(
            app.has_workspace(),
            "AppBackend must have data root after opening"
        );
        assert_eq!(app.workspace_path().to_string(), path_str);

        // projects subdirectory must be created
        let projects_path = dir.path().join("projects");
        assert!(
            projects_path.exists(),
            "projects subdirectory must be created"
        );

        // Close workspace
        app.close_workspace();
        assert!(
            !app.has_workspace(),
            "AppBackend must not have data root after closing"
        );

        // Reopen existing data root
        app.internal_open_data_root(&path_str);
        assert!(
            app.has_workspace(),
            "AppBackend must have data root after reopening"
        );
    }
}

// =============================================================================
// Issue #1072 B5-5：AppBackend 的 QML 门面（CXX-Qt）
// =============================================================================
//
// `AppBackend` 本体已不再是 QObject（它被 `AppRef` 以 `Rc<RefCell<..>>` 共享，
// 所有域后端都直接调它的业务方法）。QML 只用到很少几个平台能力，这里用一个
// 薄 QObject 门面转发，名字仍是 `appBackend`。

#[cxx_qt::bridge]
pub mod app_backend_qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "app_backend_object_new"]
        fn make_unique() -> UniquePtr<AppBackendObject>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(QString, system_color_scheme, READ = system_color_scheme, NOTIFY = system_color_scheme_changed)]
        #[qproperty(bool, debug_qml_enabled, READ = debug_qml_enabled)]
        type AppBackendObject = super::AppBackendObjectRust;

        fn system_color_scheme(self: &AppBackendObject) -> QString;
        fn debug_qml_enabled(self: &AppBackendObject) -> bool;

        #[qsignal]
        fn system_color_scheme_changed(self: Pin<&mut AppBackendObject>);

        #[qinvokable]
        fn query_system_color_scheme(self: Pin<&mut AppBackendObject>);
        #[qinvokable]
        fn apply_window_dark_mode(self: Pin<&mut AppBackendObject>, is_dark: bool);
        #[qinvokable]
        fn copy_text_to_clipboard(self: Pin<&mut AppBackendObject>, text: QString) -> QString;
        #[qinvokable]
        fn available_screen_geometry_json(self: Pin<&mut AppBackendObject>) -> QString;
        #[qinvokable]
        fn debug_module_enabled_qml(self: Pin<&mut AppBackendObject>, module: QString) -> bool;
        #[qinvokable]
        fn log_qml(
            self: Pin<&mut AppBackendObject>,
            level: QString,
            module: QString,
            event: QString,
            message: QString,
        );
    }
}

/// QML 门面持有的业务引用。
#[derive(Default)]
pub struct AppBackendObjectRust {
    pub(crate) app: crate::backend::AppRef,
}

/// 构造 QML 用的 `appBackend` 对象。
pub fn new_app_backend_object(
    app: crate::backend::AppRef,
) -> cxx::UniquePtr<app_backend_qobject::AppBackendObject> {
    let mut backend = app_backend_qobject::app_backend_object_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

fn from_qstring(value: QString) -> cxx_qt_lib::QString {
    value.to_string().into()
}

impl app_backend_qobject::AppBackendObject {
    fn system_color_scheme(&self) -> cxx_qt_lib::QString {
        let value = self
            .rust()
            .app
            .with_app(|app| app.system_color_scheme())
            .unwrap_or_default();
        from_qstring(value)
    }

    fn debug_qml_enabled(&self) -> bool {
        self.rust()
            .app
            .with_app(|app| app.debug_qml_enabled())
            .unwrap_or(false)
    }

    fn query_system_color_scheme(mut self: std::pin::Pin<&mut Self>) {
        let result = self
            .as_mut()
            .rust_mut()
            .app
            .with_app_mut(|app| app.query_system_color_scheme());
        if result.is_ok() {
            self.as_mut().system_color_scheme_changed();
        }
    }

    fn apply_window_dark_mode(mut self: std::pin::Pin<&mut Self>, is_dark: bool) {
        let _ = self
            .as_mut()
            .rust_mut()
            .app
            .with_app_mut(|app| app.apply_window_dark_mode(is_dark));
    }

    fn copy_text_to_clipboard(
        mut self: std::pin::Pin<&mut Self>,
        text: cxx_qt_lib::QString,
    ) -> cxx_qt_lib::QString {
        let text = String::from(&text);
        self.as_mut()
            .rust_mut()
            .app
            .with_app(|app| app.copy_text_to_clipboard_json(&text))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json())
            .into()
    }

    fn available_screen_geometry_json(mut self: std::pin::Pin<&mut Self>) -> cxx_qt_lib::QString {
        let value = self
            .as_mut()
            .rust_mut()
            .app
            .with_app(|app| app.available_screen_geometry_json())
            .unwrap_or_default();
        from_qstring(value)
    }

    fn debug_module_enabled_qml(
        mut self: std::pin::Pin<&mut Self>,
        module: cxx_qt_lib::QString,
    ) -> bool {
        let module = String::from(&module);
        self.as_mut()
            .rust_mut()
            .app
            .with_app(|app| app.debug_module_enabled_qml(&module))
            .unwrap_or(false)
    }

    fn log_qml(
        mut self: std::pin::Pin<&mut Self>,
        level: cxx_qt_lib::QString,
        module: cxx_qt_lib::QString,
        event: cxx_qt_lib::QString,
        message: cxx_qt_lib::QString,
    ) {
        let level = String::from(&level);
        let module = String::from(&module);
        let event = String::from(&event);
        let message = String::from(&message);
        let _ = self
            .as_mut()
            .rust_mut()
            .app
            .with_app(|app| app.log_qml(&level, &module, &event, &message));
    }
}
