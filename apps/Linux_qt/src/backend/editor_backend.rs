// =============================================================================
// editor_backend.rs — 编辑器与写作统计领域 QObject 后端适配层
// =============================================================================
//
// 引用了什么：
// - super::*：引入 AppBackend 核心后端的全部方法与结构体。
// - crate::backend::AppRef：用于安全访问全局 AppBackend 指针以读取/更新正文状态与字数信息。
//
// 干什么的：
// - 实现 EditorBackend 结构体，作为 QML 中 "editorBackend" 对象的桥梁。
// - 负责编辑器核心章节读取（open_chapter & get_chapter_content）、防误删安全保存（save_chapter）、正文清空（clear_chapter_content）以及字数重新计算（calculate_word_count）。
// - 编辑器侧只负责把编辑事实交给章节 actor；写作统计由 Core 的已落盘 journal
//   事实生成，界面通过 Explorer / 写作状态异步快照读取，不再暴露旧同步统计入口。
// - 客户端日志上报（log_qml）。
// - 提供动作命令注册与调度执行机制（list_registered_actions & execute_action），作为 Action-Driven UI 智能体的重要旁路底座。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/mod.rs 引用，用于实例化编辑器后端并绑定为 QML 全局上下文属性。
// =============================================================================

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};

use super::*;
use crate::backend::chapter_save_queue;
use crate::backend::AppRef;
use crate::backend::DomainSnapshot;
use rfd::FileDialog;

/// Issue #1059：QML 轮询/等待后台保存回执时携带的“当前编辑器文档”身份。
///
/// 只有请求身份 + 保存会话仍匹配当前文档时才允许应用 current_save_status
/// 等副作用；旧会话的回执只返回数据，不改写新文档状态。
struct ChapterSaveCurrentDocument {
    project_id: String,
    volume_id: String,
    chapter_id: String,
    session_id: u64,
}

/// 章节切换目标。切章队列与是否必须保存都由后端会话状态裁决，QML 只发意图。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChapterSwitchTarget {
    project_id: String,
    volume_id: String,
    chapter_id: String,
}

#[derive(Clone, Debug)]
struct ChapterSwitchRequest {
    request_id: u32,
    target: ChapterSwitchTarget,
}

#[derive(Clone, Debug)]
struct ChapterSwitchOpening {
    request: ChapterSwitchRequest,
    open_seq: u64,
}

/// 编辑器会话事实：由 QML 在编辑事务、保存回执、加载完成等边界同步进来；
/// 是否可跳过保存、排队哪个目标、丢弃哪份旧结果只在 Rust 侧决定。
#[derive(Clone, Debug)]
struct EditorSessionFacts {
    project_id: String,
    volume_id: String,
    chapter_id: String,
    editor_revision: i64,
    saved_revision: i64,
    version_installed: bool,
    pending_save_count: u32,
    switch_blocked: bool,
}

impl Default for EditorSessionFacts {
    fn default() -> Self {
        Self {
            project_id: String::new(),
            volume_id: String::new(),
            chapter_id: String::new(),
            editor_revision: -1,
            saved_revision: -1,
            version_installed: false,
            pending_save_count: 0,
            switch_blocked: false,
        }
    }
}

#[derive(Default)]
struct ChapterSwitchState {
    latest: Option<ChapterSwitchRequest>,
    opening: Option<ChapterSwitchOpening>,
    waiting_save: bool,
    next_open_seq: u64,
}

/// 构造开章后台任务的 Core 错误信封 JSON（与 open_chapter 失败信封同形）。
fn chapter_open_error_json(message: &str) -> String {
    let error = writer_core::api::WriterError::Other(message.to_string());
    writer_core::api::ResultEnvelope::<()>::error(error).to_json_string()
}

fn correction_dictionary_resources_value(resources: Vec<(String, bool)>) -> serde_json::Value {
    serde_json::Value::Array(
        resources
            .into_iter()
            .map(|(name, ready)| serde_json::json!({ "name": name, "ready": ready }))
            .collect(),
    )
}

#[path = "chapter_operations.rs"]
mod chapter_operations;
#[path = "writing_stats.rs"]
pub(crate) mod writing_stats;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "editor_backend_new"]
        fn make_unique() -> UniquePtr<EditorBackend>;
    }

    extern "RustQt" {
        // Issue #1072 评论 B5：属性自定义 READ/WRITE，通知信号沿用迁移前的名字。
        #[qobject]
        #[qproperty(QString, save_status, READ = save_status, WRITE = set_save_status, NOTIFY = save_status_changed)]
        #[qproperty(i32, word_count, READ = word_count, WRITE = set_word_count, NOTIFY = word_count_changed)]
        #[qproperty(QString, error_message, READ = error_message, NOTIFY = error_occurred)]
        type EditorBackend = super::EditorBackendRust;

        fn save_status(self: &EditorBackend) -> QString;
        fn set_save_status(self: Pin<&mut EditorBackend>, value: QString);
        fn word_count(self: &EditorBackend) -> i32;
        fn set_word_count(self: Pin<&mut EditorBackend>, value: i32);
        fn error_message(self: &EditorBackend) -> QString;

        #[qsignal]
        fn save_status_changed(self: Pin<&mut EditorBackend>);
        #[qsignal]
        fn word_count_changed(self: Pin<&mut EditorBackend>);
        #[qsignal]
        fn error_occurred(self: Pin<&mut EditorBackend>);
        #[qsignal]
        fn clear_editor(self: Pin<&mut EditorBackend>);
        #[qsignal]
        fn writing_stats_dashboard_ready(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            snapshot: QString,
        );
        #[qsignal]
        fn writing_stats_dashboard_failed(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            message: QString,
        );
        #[qsignal]
        fn writing_stats_explorer_ready(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            snapshot: QString,
        );
        #[qsignal]
        fn writing_stats_explorer_failed(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            message: QString,
        );
        #[qsignal]
        fn writing_stats_calendar_ready(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            snapshot: QString,
        );
        #[qsignal]
        fn writing_stats_calendar_failed(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            message: QString,
        );
        #[qsignal]
        fn writing_status_ready(self: Pin<&mut EditorBackend>, request_id: u32, status: QString);
        #[qsignal]
        fn writing_status_failed(self: Pin<&mut EditorBackend>, request_id: u32, message: QString);
        #[qsignal]
        fn correction_check_ready(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            text_revision: u64,
            snapshot_json: QString,
        );
        #[qsignal]
        fn correction_check_failed(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            text_revision: u64,
            message: QString,
        );
        #[qsignal]
        fn correction_edits_applied(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            success: bool,
            message: QString,
        );
        /// 后端切章队列完成：只把最新目标的开章结果交给前端渲染。
        #[qsignal]
        fn chapter_switch_ready(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            result_json: QString,
        );
        /// 后端切章取消/失败：superseded 只取消旧请求，不清前端的加载屏障。
        #[qsignal]
        fn chapter_switch_failed(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            reason: QString,
        );

        #[qinvokable]
        fn calculate_word_count(self: Pin<&mut EditorBackend>, text: QString);
        #[qinvokable]
        fn format_plain_text(self: Pin<&mut EditorBackend>, text: QString) -> QString;
        #[qinvokable]
        fn open_chapter(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> QString;
        /// 前端事件边界：同步编辑器会话 revision/保存会话/阻塞标志，不在这里做切章决策。
        #[qinvokable]
        fn sync_editor_session_state(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            editor_revision: i64,
            saved_revision: i64,
            version_installed: bool,
            pending_save_count: u32,
            switch_blocked: bool,
        );
        /// 发起切章：1=已开始读新章；2=需先保存当前章；3=已排队到在途切章；
        /// 0=拒绝。QML 不判断干净/脏，只按返回码动作。
        #[qinvokable]
        fn begin_chapter_switch(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> u32;
        /// 前端执行完“保存当前章”后回调；后端据此丢弃过期目标或开始读最新目标。
        #[qinvokable]
        fn complete_chapter_switch_save(self: Pin<&mut EditorBackend>, ok: bool);
        #[qinvokable]
        fn get_chapter_content(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> QString;
        #[qinvokable]
        fn save_chapter(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            content: QString,
            allow_empty_overwrite: bool,
        ) -> QString;
        #[qinvokable]
        fn save_chapter_versioned(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            content: QString,
            allow_empty_overwrite: bool,
            expected_generation: QString,
            expected_revision: i64,
            expected_content_sha256: QString,
            base_content: QString,
        ) -> QString;
        #[qinvokable]
        fn enqueue_chapter_save_versioned(
            self: Pin<&mut EditorBackend>,
            snapshot_meta_json: QString,
            content: QString,
            base_content: QString,
        ) -> u32;
        #[qinvokable]
        fn poll_chapter_save_result(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            current_project_id: QString,
            current_volume_id: QString,
            current_chapter_id: QString,
            current_session_id: u64,
        ) -> QString;
        #[qinvokable]
        fn wait_chapter_save_result(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            timeout_ms: u32,
            current_project_id: QString,
            current_volume_id: QString,
            current_chapter_id: QString,
            current_session_id: u64,
        ) -> QString;
        #[qinvokable]
        fn abandon_chapter_save_session(self: Pin<&mut EditorBackend>, session_id: u64);
        #[qinvokable]
        fn read_chapter_version(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> QString;
        #[qinvokable]
        fn clear_chapter_content(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> QString;
        #[qinvokable]
        fn record_editor_change_stats(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            cause: QString,
            inserted_chars: u32,
            deleted_chars: u32,
            changes_json: QString,
            base_revision: u64,
            new_revision: u64,
            old_selection_anchor: u64,
            old_selection_head: u64,
            new_selection_anchor: u64,
            new_selection_head: u64,
            baseline_text: QString,
            baseline_provided: bool,
            before_text_sha256: QString,
            after_text_sha256: QString,
            editor_session_id: u64,
            base_generation: QString,
            base_chapter_revision: u64,
            base_chapter_sha256: QString,
        ) -> QString;
        #[qinvokable]
        fn update_chapter_draft_text(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            session_id: u64,
            text: QString,
            revision: u64,
            sha256: QString,
            base_generation: QString,
            base_revision: u64,
            base_sha256: QString,
            editor_base_revision: u64,
            force: bool,
        );
        #[qinvokable]
        fn restore_project_chapter_drafts(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
        ) -> u32;
        #[qinvokable]
        fn chapter_draft_restore_status(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
        ) -> QString;
        #[qinvokable]
        fn chapter_draft_snapshot(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            chapter_id: QString,
        ) -> QString;
        #[qinvokable]
        fn replay_chapter_proof_object(
            self: Pin<&mut EditorBackend>,
            request_json: QString,
        ) -> QString;
        #[qinvokable]
        fn export_chapter_proof_object(
            self: Pin<&mut EditorBackend>,
            chapter_id: QString,
            device_id: QString,
        ) -> QString;
        #[qinvokable]
        fn request_writing_stats_dashboard(self: Pin<&mut EditorBackend>, request_id: u32);
        #[qinvokable]
        fn cached_writing_stats_explorer(
            self: Pin<&mut EditorBackend>,
            preset: QString,
            start_date: QString,
            end_date: QString,
        ) -> QString;
        #[qinvokable]
        fn request_writing_stats_explorer(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            preset: QString,
            start_date: QString,
            end_date: QString,
        );
        #[qinvokable]
        fn request_writing_stats_calendar(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            year: i32,
        );
        #[qinvokable]
        fn request_writing_status(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
        );
        #[qinvokable]
        fn set_correction_model_path(self: Pin<&mut EditorBackend>, path: QString) -> QString;
        #[qinvokable]
        fn pick_correction_model_path(self: Pin<&mut EditorBackend>) -> QString;
        #[qinvokable]
        fn import_correction_dictionary(self: Pin<&mut EditorBackend>) -> QString;
        #[qinvokable]
        fn correction_dictionary_status(self: Pin<&mut EditorBackend>) -> QString;
        #[qinvokable]
        fn request_correction_chapter(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            text: QString,
        );
        #[qinvokable]
        fn request_correction_segment(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            text: QString,
            start_byte: u32,
            end_byte: u32,
        );
        #[qinvokable]
        fn request_correction_snapshot(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            text: QString,
        );
        #[qinvokable]
        fn request_correction_edits(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            base_revision: u64,
            edits_json: QString,
            text: QString,
        );
        #[qinvokable]
        fn apply_correction_edits(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            base_revision: u64,
            edits_json: QString,
        );
        #[qinvokable]
        fn release_correction_session(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            chapter_id: QString,
        );
        #[qinvokable]
        fn request_correction_pending(
            self: Pin<&mut EditorBackend>,
            request_id: u32,
            project_id: QString,
            chapter_id: QString,
            session_id: u64,
            text_revision: u64,
            text: QString,
        );
        #[qinvokable]
        fn ignore_correction(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            chapter_id: QString,
            rule_id: QString,
            original: QString,
            scope: QString,
            text_revision: u64,
            start_byte: u32,
            end_byte: u32,
        ) -> QString;
        #[qinvokable]
        fn list_correction_ignores(self: Pin<&mut EditorBackend>, project_id: QString) -> QString;
        #[qinvokable]
        fn remove_correction_ignore(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            scope: QString,
            rule_id: QString,
            original: QString,
        ) -> QString;
        #[qinvokable]
        fn add_correction_dictionary_entry(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            entry: QString,
        ) -> QString;
        #[qinvokable]
        fn add_correction_dictionary_entry_with_kind(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            entry: QString,
            kind: QString,
        ) -> QString;
        #[qinvokable]
        fn add_correction_entity_name(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            canonical: QString,
            name: QString,
            kind: QString,
        ) -> QString;
        #[qinvokable]
        fn get_correction_entity_names(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
        ) -> QString;
        #[qinvokable]
        fn remove_correction_entity_name(
            self: Pin<&mut EditorBackend>,
            project_id: QString,
            canonical: QString,
            name: QString,
        ) -> QString;
        #[qinvokable]
        fn flush_recent_edits(self: Pin<&mut EditorBackend>);
        #[qinvokable]
        fn writing_session_heartbeat(self: Pin<&mut EditorBackend>);
        #[qinvokable]
        fn pause_writing_session(self: Pin<&mut EditorBackend>, reason: QString);
        #[qinvokable]
        fn resume_writing_session(self: Pin<&mut EditorBackend>);
        #[qinvokable]
        fn close_writing_session(self: Pin<&mut EditorBackend>, reason: QString);
        #[qinvokable]
        fn close_writing_session_and_wait(
            self: Pin<&mut EditorBackend>,
            reason: QString,
        ) -> QString;
        #[qinvokable]
        fn has_selected_chapter(self: Pin<&mut EditorBackend>) -> bool;
        #[qinvokable]
        fn clear_editor_state(self: Pin<&mut EditorBackend>);
        #[qinvokable]
        fn log_qml(
            self: Pin<&mut EditorBackend>,
            level: QString,
            module: QString,
            event: QString,
            message: QString,
        );
        #[qinvokable]
        fn list_registered_actions(self: Pin<&mut EditorBackend>) -> QString;
        #[qinvokable]
        fn execute_action(
            self: Pin<&mut EditorBackend>,
            action_id: QString,
            args_json: QString,
            context_json: QString,
        ) -> QString;
    }

    impl cxx_qt::Threading for EditorBackend {}
}

pub use qobject::EditorBackend;

/// Issue #1072：从 Rust 侧构造编辑器后端（QML 里 `editorBackend` 上下文属性）。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::EditorBackend> {
    let mut backend = qobject::editor_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

fn to_qstring(value: &cxx_qt_lib::QString) -> QString {
    String::from(value).as_str().into()
}

fn from_qstring(value: QString) -> cxx_qt_lib::QString {
    value.to_string().into()
}
/// 编辑器业务层的事件，由 QML 包装层统一转成 QObject 信号。
///
/// 业务层不再是 QObject，不能直接发信号；信号改成事件入队，包装层在一次
/// 调用返回后统一 flush，保证信号仍然从 GUI 线程、按调用顺序发出。
#[derive(Debug)]
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) enum EditorEvent {
    SaveStatusChanged,
    WordCountChanged,
    ErrorOccurred,
    ClearEditor,
    WritingStatsDashboardFailed(u32, String),
    WritingStatsExplorerFailed(u32, String),
    WritingStatsCalendarFailed(u32, String),
    WritingStatusFailed(u32, String),
    CorrectionCheckFailed(u32, u64, String),
    CorrectionEditsApplied(u32, String, String, u64, bool, String),
    ChapterSwitchOpen {
        open_seq: u64,
        project_id: String,
        volume_id: String,
        chapter_id: String,
    },
    ChapterSwitchReady {
        request_id: u32,
        result_json: String,
    },
    ChapterSwitchFailed {
        request_id: u32,
        reason: String,
    },
}

/// 编辑器业务层：不再依赖 QObject，可在任何线程之外单独测试。
#[derive(Default)]
pub struct EditorBackendRust {
    app: AppRef,
    events: std::cell::RefCell<Vec<EditorEvent>>,
    session: EditorSessionFacts,
    chapter_switch: ChapterSwitchState,
}

impl EditorBackendRust {
    pub fn new(app: AppRef) -> Self {
        Self {
            app,
            ..Default::default()
        }
    }
    fn push_event(&self, event: EditorEvent) {
        self.events.borrow_mut().push(event);
    }
    fn drain_events(&self) -> Vec<EditorEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn with_app<R>(
        &self,
        f: impl FnOnce(&AppBackend) -> R,
    ) -> Result<R, crate::backend::AppBorrowError> {
        self.app.with_app(f)
    }
    fn with_app_mut<R>(
        &self,
        f: impl FnOnce(&mut AppBackend) -> R,
    ) -> Result<R, crate::backend::AppBorrowError> {
        self.app.with_app_mut(f)
    }
    fn snap(&self) -> std::cell::Ref<'_, DomainSnapshot> {
        self.app.snapshot().borrow()
    }
    fn save_status(&self) -> QString {
        self.snap().save_status.clone().into()
    }
    fn set_save_status(&mut self, val: QString) {
        if self.with_app_mut(|app| app.set_save_status(val)).is_ok() {
            self.push_event(EditorEvent::SaveStatusChanged);
        }
    }
    fn word_count(&self) -> i32 {
        self.snap().word_count
    }
    fn set_word_count(&mut self, val: i32) {
        if self.with_app_mut(|app| app.set_word_count(val)).is_ok() {
            self.push_event(EditorEvent::WordCountChanged);
        }
    }
    fn error_message(&self) -> QString {
        self.snap().error_message.clone().into()
    }
    fn calculate_word_count(&mut self, text: QString) {
        if self
            .with_app_mut(|app| app.calculate_word_count(text))
            .is_ok()
        {
            self.push_event(EditorEvent::WordCountChanged);
        }
    }
    /// Issue #1073：开章只保留一条 Core DTO 直接序列化路径，不再
    /// `open_chapter → QJsonObject → QString` 二次转换。
    fn open_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QString {
        let result =
            self.with_app_mut(|app| app.open_chapter_json(project_id, volume_id, chapter_id));
        result.unwrap_or_else(|_| {
            QString::from(crate::backend::json_utils::borrow_conflict_error_json())
        })
    }
    fn get_chapter_content(
        &self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QString {
        self.with_app(|app| app.get_chapter_content(project_id, volume_id, chapter_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }

    fn sync_editor_session_state(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        editor_revision: i64,
        saved_revision: i64,
        version_installed: bool,
        pending_save_count: u32,
        switch_blocked: bool,
    ) {
        self.session = EditorSessionFacts {
            project_id: project_id.to_string(),
            volume_id: volume_id.to_string(),
            chapter_id: chapter_id.to_string(),
            editor_revision,
            saved_revision,
            version_installed,
            pending_save_count,
            switch_blocked,
        };
    }

    fn switch_target_is_current(&self, target: &ChapterSwitchTarget) -> bool {
        !self.session.chapter_id.is_empty()
            && self.session.project_id == target.project_id
            && self.session.volume_id == target.volume_id
            && self.session.chapter_id == target.chapter_id
    }

    fn switch_can_skip_save(&self) -> bool {
        let session = &self.session;
        !session.switch_blocked
            && session.pending_save_count == 0
            && session.version_installed
            && !session.chapter_id.is_empty()
            && session.editor_revision >= 0
            && session.editor_revision == session.saved_revision
    }

    fn push_chapter_switch_failed(&self, request_id: u32, reason: &str) {
        self.push_event(EditorEvent::ChapterSwitchFailed {
            request_id,
            reason: reason.to_string(),
        });
    }

    fn start_chapter_switch_open(&mut self, request: ChapterSwitchRequest) {
        self.chapter_switch.next_open_seq = self.chapter_switch.next_open_seq.wrapping_add(1);
        let open_seq = self.chapter_switch.next_open_seq;
        self.chapter_switch.opening = Some(ChapterSwitchOpening {
            request: request.clone(),
            open_seq,
        });
        self.chapter_switch.latest = Some(request.clone());
        self.push_event(EditorEvent::ChapterSwitchOpen {
            open_seq,
            project_id: request.target.project_id,
            volume_id: request.target.volume_id,
            chapter_id: request.target.chapter_id,
        });
    }

    /// 切章唯一入口：干净/无当前章直接后台读章；脏或有保存屏障则要求前端先保存。
    /// 保存期间/读章期间的新点击只替换后端队列里的最新目标。
    fn begin_chapter_switch(
        &mut self,
        request_id: u32,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> u32 {
        let target = ChapterSwitchTarget {
            project_id: project_id.to_string(),
            volume_id: volume_id.to_string(),
            chapter_id: chapter_id.to_string(),
        };
        if target.project_id.is_empty()
            || target.volume_id.is_empty()
            || target.chapter_id.is_empty()
        {
            return 0;
        }
        let request = ChapterSwitchRequest { request_id, target };
        if self.chapter_switch.opening.is_some() || self.chapter_switch.waiting_save {
            if let Some(previous) = self.chapter_switch.latest.replace(request) {
                if previous.request_id != request_id {
                    self.push_chapter_switch_failed(previous.request_id, "superseded");
                }
            }
            return 3;
        }
        let switching_chapter = !self.session.chapter_id.is_empty()
            && !self.switch_target_is_current(&request.target);
        self.chapter_switch.latest = Some(request.clone());
        if !switching_chapter || self.switch_can_skip_save() {
            self.start_chapter_switch_open(request);
            return 1;
        }
        self.chapter_switch.waiting_save = true;
        2
    }

    fn complete_chapter_switch_save(&mut self, ok: bool) {
        if !self.chapter_switch.waiting_save {
            return;
        }
        self.chapter_switch.waiting_save = false;
        if !ok {
            if let Some(latest) = self.chapter_switch.latest.take() {
                self.push_chapter_switch_failed(latest.request_id, "save_failed");
            }
            return;
        }
        if let Some(latest) = self.chapter_switch.latest.clone() {
            self.start_chapter_switch_open(latest);
        }
    }

    /// 后台读章结果回到 GUI 线程：若期间已点新目标，旧结果直接丢弃并接续
    /// 最新目标；只有仍是最新目标时才把 Core 结果交给前端应用。
    fn complete_chapter_switch_open(&mut self, open_seq: u64, result_json: String) {
        let Some(opening) = self.chapter_switch.opening.clone() else {
            return;
        };
        if opening.open_seq != open_seq {
            return;
        }
        self.chapter_switch.opening = None;
        let Some(latest) = self.chapter_switch.latest.clone() else {
            return;
        };
        if latest.target == opening.request.target {
            self.chapter_switch.latest = None;
            self.push_event(EditorEvent::ChapterSwitchReady {
                request_id: latest.request_id,
                result_json,
            });
        } else {
            self.start_chapter_switch_open(latest);
        }
    }

    fn save_chapter_object(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        content: QString,
        allow_empty_overwrite: bool,
    ) -> QJsonObject {
        let result = self.with_app_mut(|app| {
            app.save_chapter(
                project_id,
                volume_id,
                chapter_id,
                content,
                allow_empty_overwrite,
            )
        });
        if result.is_ok() {
            self.push_event(EditorEvent::SaveStatusChanged);
        }
        result.unwrap_or_else(|_| {
            qjson_object_from_json(&crate::backend::json_utils::borrow_conflict_error_json())
        })
    }
    fn save_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        content: QString,
        allow_empty_overwrite: bool,
    ) -> QString {
        let result = self.save_chapter_object(
            project_id,
            volume_id,
            chapter_id,
            content,
            allow_empty_overwrite,
        );
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }
    #[allow(clippy::too_many_arguments)]
    fn save_chapter_versioned_object(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        content: QString,
        allow_empty_overwrite: bool,
        expected_generation: QString,
        expected_revision: i64,
        expected_content_sha256: QString,
        base_content: QString,
    ) -> QJsonObject {
        let result = self.with_app_mut(|app| {
            app.save_chapter_versioned(
                project_id,
                volume_id,
                chapter_id,
                content,
                allow_empty_overwrite,
                expected_generation,
                expected_revision,
                expected_content_sha256,
                base_content,
            )
        });
        if result.is_ok() {
            self.push_event(EditorEvent::SaveStatusChanged);
        }
        result.unwrap_or_else(|_| {
            qjson_object_from_json(&crate::backend::json_utils::borrow_conflict_error_json())
        })
    }
    fn save_chapter_versioned(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        content: QString,
        allow_empty_overwrite: bool,
        expected_generation: QString,
        expected_revision: i64,
        expected_content_sha256: QString,
        base_content: QString,
    ) -> QString {
        let result = self.save_chapter_versioned_object(
            project_id,
            volume_id,
            chapter_id,
            content,
            allow_empty_overwrite,
            expected_generation,
            expected_revision,
            expected_content_sha256,
            base_content,
        );
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }
    /// Issue #1059：把一份不可变保存快照交给后台有序提交队列，立刻返回 request id。
    ///
    /// QML 只构造快照（章节身份、正文、base 版本/base 正文、allow_empty、
    /// 编辑器快照 revision/sha256）；写盘、base 链推进、冲突材料落盘都在
    /// 单一 worker 上串行完成。这里不读取也不改写 QML 的 committedChapter*。
    fn enqueue_chapter_save_versioned(
        &mut self,
        snapshot_meta_json: QString,
        content: QString,
        base_content: QString,
    ) -> u32 {
        let request_id = chapter_save_queue::next_request_id();
        let meta = match chapter_save_queue::ChapterSaveSnapshotMeta::parse(
            &snapshot_meta_json.to_string(),
        ) {
            Ok(meta) => meta,
            Err(error) => {
                crate::backend::app_backend::debug_error_static(
                    "chapter_save_queue",
                    "enqueue_snapshot_invalid",
                    &error,
                );
                return 0;
            }
        };
        let identity = meta.identity(request_id);
        let content: std::sync::Arc<str> = std::sync::Arc::from(content.to_string());
        let expected = meta.expected_version();
        let base_content = base_content.to_string();
        let base_content = (!base_content.is_empty()).then_some(base_content);

        let Some((data_root, projects_root, layout)) = self
            .with_app(|app| app.annotation_task_context())
            .ok()
            .flatten()
        else {
            chapter_save_queue::fail_before_enqueue(
                identity,
                content,
                chapter_save_queue::ChapterSaveError {
                    code: "CORE_ERROR".to_string(),
                    message_key: "error.core_error".to_string(),
                    message_args: serde_json::json!({}),
                    raw_error: "Core not initialized".to_string(),
                    conflict: false,
                },
            );
            return request_id;
        };
        let request = chapter_save_queue::ChapterSaveRequest {
            identity,
            content,
            allow_empty_overwrite: meta.allow_empty_overwrite,
            expected,
            base_content,
            context: chapter_save_queue::ChapterSaveContext::new(
                &data_root,
                &projects_root,
                &layout,
            ),
        };
        if let Err(error) = chapter_save_queue::enqueue(request) {
            chapter_save_queue::complete_error(
                request_id,
                chapter_save_queue::ChapterSaveError {
                    code: "SAVE_QUEUE_UNAVAILABLE".to_string(),
                    message_key: "error.core_error".to_string(),
                    message_args: serde_json::json!({}),
                    raw_error: error,
                    conflict: false,
                },
                false,
                String::new(),
            );
        }
        request_id
    }

    /// Issue #1059：轮询后台保存回执。终态只应用一次 current_save_status /
    /// 搜索索引；重复轮询只返回同一份 JSON，不重复产生副作用。
    fn poll_chapter_save_result_object(
        &mut self,
        request_id: u32,
        current_project_id: QString,
        current_volume_id: QString,
        current_chapter_id: QString,
        current_session_id: u64,
    ) -> QJsonObject {
        let current = ChapterSaveCurrentDocument {
            project_id: current_project_id.to_string(),
            volume_id: current_volume_id.to_string(),
            chapter_id: current_chapter_id.to_string(),
            session_id: current_session_id,
        };
        match chapter_save_queue::poll(request_id) {
            Some(snapshot) => self.chapter_save_result_object(snapshot, &current, false),
            None => serde_to_qjson_object(serde_json::json!({
                "status": "unknown",
                "success": false,
                "terminal": true,
                "requestId": request_id,
                "timedOut": false,
                "changedEntities": []
            })),
        }
    }
    fn poll_chapter_save_result(
        &mut self,
        request_id: u32,
        current_project_id: QString,
        current_volume_id: QString,
        current_chapter_id: QString,
        current_session_id: u64,
    ) -> QString {
        let result = self.poll_chapter_save_result_object(
            request_id,
            current_project_id,
            current_volume_id,
            current_chapter_id,
            current_session_id,
        );
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    /// Issue #1059：切章 / 同步 / 跨卷移动等需要落盘保证的边界使用。
    ///
    /// 只等待 worker 写盘（I/O 不在 GUI 线程执行），超时返回 pending + timedOut，
    /// 调用方必须阻止切章/同步，不能把“还没写完”当成完成。
    fn wait_chapter_save_result_object(
        &mut self,
        request_id: u32,
        timeout_ms: u32,
        current_project_id: QString,
        current_volume_id: QString,
        current_chapter_id: QString,
        current_session_id: u64,
    ) -> QJsonObject {
        let current = ChapterSaveCurrentDocument {
            project_id: current_project_id.to_string(),
            volume_id: current_volume_id.to_string(),
            chapter_id: current_chapter_id.to_string(),
            session_id: current_session_id,
        };
        let timeout = std::time::Duration::from_millis(u64::from(timeout_ms.clamp(50, 10_000)));
        match chapter_save_queue::wait(request_id, timeout) {
            chapter_save_queue::ChapterSaveWait::Found(snapshot) => {
                self.chapter_save_result_object(snapshot, &current, false)
            }
            chapter_save_queue::ChapterSaveWait::Timeout => {
                serde_to_qjson_object(serde_json::json!({
                    "status": "pending",
                    "success": false,
                    "terminal": false,
                    "requestId": request_id,
                    "timedOut": true,
                    "changedEntities": []
                }))
            }
            chapter_save_queue::ChapterSaveWait::Unknown => {
                serde_to_qjson_object(serde_json::json!({
                    "status": "unknown",
                    "success": false,
                    "terminal": true,
                    "requestId": request_id,
                    "timedOut": false,
                    "changedEntities": []
                }))
            }
        }
    }
    fn wait_chapter_save_result(
        &mut self,
        request_id: u32,
        timeout_ms: u32,
        current_project_id: QString,
        current_volume_id: QString,
        current_chapter_id: QString,
        current_session_id: u64,
    ) -> QString {
        let result = self.wait_chapter_save_result_object(
            request_id,
            timeout_ms,
            current_project_id,
            current_volume_id,
            current_chapter_id,
            current_session_id,
        );
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    /// Issue #1069：QML 明确放弃旧保存会话的结果订阅。只放弃结果交付与
    /// 正文副本，不取消已经开始的 Core 写盘。
    fn abandon_chapter_save_session(&mut self, session_id: u64) {
        chapter_save_queue::abandon_session_results(session_id);
    }

    /// 把队列回执转成 QML JSON，并在第一次读到终态时应用保存副作用。
    fn chapter_save_result_object(
        &mut self,
        snapshot: chapter_save_queue::ChapterSaveSnapshot,
        current: &ChapterSaveCurrentDocument,
        timed_out: bool,
    ) -> QJsonObject {
        let identity = &snapshot.identity;
        let document_matches = identity.project_id == current.project_id
            && identity.volume_id == current.volume_id
            && identity.chapter_id == current.chapter_id
            && identity.session_id == current.session_id;
        let apply_side_effects = snapshot.delivered_now && document_matches;
        let mut value = match &snapshot.outcome {
            chapter_save_queue::ChapterSaveOutcome::Pending => serde_json::json!({
                "success": false,
                "status": "pending",
                "changedEntities": []
            }),
            chapter_save_queue::ChapterSaveOutcome::Ok(receipt) => {
                if apply_side_effects {
                    let _ = self.with_app_mut(|app| {
                        app.apply_chapter_save_success(
                            &identity.project_id,
                            &identity.volume_id,
                            &identity.chapter_id,
                            &snapshot.content,
                        );
                    });
                    self.push_event(EditorEvent::SaveStatusChanged);
                }
                let mut value = AppBackend::chapter_save_success_value(receipt);
                if let serde_json::Value::Object(ref mut map) = value {
                    map.insert("status".to_string(), serde_json::json!("ok"));
                }
                value
            }
            chapter_save_queue::ChapterSaveOutcome::Superseded { by } => serde_json::json!({
                // 同一会话更新的快照已经接替本请求：不写盘、不推进 base，
                // QML 把等待方续接到接替者的回执上。
                "success": false,
                "status": "superseded",
                "supersededBy": by,
                "changedEntities": []
            }),
            chapter_save_queue::ChapterSaveOutcome::Error(error) => {
                if apply_side_effects {
                    let _ = self.with_app_mut(|app| {
                        app.record_chapter_save_failure(
                            &identity.chapter_id,
                            snapshot.content.len(),
                            &error.code,
                            &error.message_key,
                            error.message_args.clone(),
                            &error.raw_error,
                        );
                    });
                    self.push_event(EditorEvent::SaveStatusChanged);
                }
                let mut value = AppBackend::chapter_save_error_value(
                    &error.code,
                    &error.message_key,
                    error.message_args.clone(),
                    &error.raw_error,
                );
                if let serde_json::Value::Object(ref mut map) = value {
                    map.insert("status".to_string(), serde_json::json!("error"));
                }
                value
            }
        };
        if let serde_json::Value::Object(map) = &mut value {
            map.insert(
                "requestId".to_string(),
                serde_json::json!(identity.request_id),
            );
            map.insert(
                "sessionId".to_string(),
                serde_json::json!(identity.session_id),
            );
            map.insert(
                "projectId".to_string(),
                serde_json::json!(identity.project_id),
            );
            map.insert(
                "volumeId".to_string(),
                serde_json::json!(identity.volume_id),
            );
            map.insert(
                "chapterId".to_string(),
                serde_json::json!(identity.chapter_id),
            );
            map.insert(
                "snapshotRevision".to_string(),
                serde_json::json!(identity.snapshot_revision),
            );
            map.insert(
                "snapshotSha256".to_string(),
                serde_json::json!(identity.snapshot_sha256),
            );
            map.insert("chained".to_string(), serde_json::json!(snapshot.chained));
            map.insert(
                "conflictPersisted".to_string(),
                serde_json::json!(matches!(
                    &snapshot.outcome,
                    chapter_save_queue::ChapterSaveOutcome::Error(error) if error.conflict
                )),
            );
            map.insert(
                "conflictDraftPath".to_string(),
                serde_json::json!(snapshot.conflict_draft_path),
            );
            map.insert("terminal".to_string(), serde_json::json!(snapshot.terminal));
            map.insert("timedOut".to_string(), serde_json::json!(timed_out));
        }
        serde_to_qjson_object(value)
    }
    fn read_chapter_version_object(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QJsonObject {
        self.with_app_mut(|app| app.read_chapter_version(project_id, volume_id, chapter_id))
            .unwrap_or_else(|_| {
                qjson_object_from_json(&crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn read_chapter_version(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QString {
        let result = self.read_chapter_version_object(project_id, volume_id, chapter_id);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }
    fn clear_chapter_content_object(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QJsonObject {
        self.with_app_mut(|app| app.clear_chapter_content(project_id, volume_id, chapter_id))
            .unwrap_or_else(|_| {
                qjson_object_from_json(&crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn clear_chapter_content(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QString {
        let result = self.clear_chapter_content_object(project_id, volume_id, chapter_id);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }
    fn record_editor_change_stats(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        cause: QString,
        inserted_chars: u32,
        deleted_chars: u32,
        changes_json: QString,
        base_revision: u64,
        new_revision: u64,
        old_selection_anchor: u64,
        old_selection_head: u64,
        new_selection_anchor: u64,
        new_selection_head: u64,
        baseline_text: QString,
        baseline_provided: bool,
        before_text_sha256: QString,
        after_text_sha256: QString,
        editor_session_id: u64,
        base_generation: QString,
        base_chapter_revision: u64,
        base_chapter_sha256: QString,
    ) -> QString {
        let parsed_cause = match cause.to_string().as_str() {
            "Typing" => writer_core::editor::EditorTransactionCause::Typing,
            "Delete" => writer_core::editor::EditorTransactionCause::Delete,
            "ImeComposition" => writer_core::editor::EditorTransactionCause::ImeComposition,
            "TypingCommit" => writer_core::editor::EditorTransactionCause::TypingCommit,
            "Paste" => writer_core::editor::EditorTransactionCause::Paste,
            "Undo" => writer_core::editor::EditorTransactionCause::Undo,
            "Redo" => writer_core::editor::EditorTransactionCause::Redo,
            "Load" => writer_core::editor::EditorTransactionCause::Load,
            "Format" => writer_core::editor::EditorTransactionCause::Format,
            "Programmatic" => writer_core::editor::EditorTransactionCause::Programmatic,
            // Issue #843: 未知 cause 不 fallback 到 Typing——那会把整批事件静默算成
            // 人工输入。记录诊断后直接 return，不落统计事件。
            unknown => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "UNKNOWN_CAUSE",
                    &format!(
                        "record_editor_change_stats skipped: unknown cause '{}'",
                        unknown
                    ),
                );
                return QString::from("");
            }
        };
        if matches!(
            parsed_cause,
            writer_core::editor::EditorTransactionCause::Typing
                | writer_core::editor::EditorTransactionCause::TypingCommit
                | writer_core::editor::EditorTransactionCause::ImeComposition
                | writer_core::editor::EditorTransactionCause::Delete
        ) && (inserted_chars > 0 || deleted_chars > 0)
        {
            let _ = self.with_app(|app| {
                app.on_human_writing_edit(
                    &project_id.to_string(),
                    &volume_id.to_string(),
                    &chapter_id.to_string(),
                )
            });
        }
        match self.with_app(|app| {
            // 编辑事实的真实会话是编辑器文档会话（切章/重开即重建），
            // 不是写作统计的活动会话；QML 传 0 时退回统计会话。
            let session_id = if editor_session_id > 0 {
                editor_session_id.to_string()
            } else {
                app.current_writing_session_id()
            };
            app.record_editor_change_stats(
                project_id,
                volume_id,
                chapter_id,
                parsed_cause,
                inserted_chars,
                deleted_chars,
                changes_json,
                session_id.into(),
                base_revision,
                new_revision,
                old_selection_anchor,
                old_selection_head,
                new_selection_anchor,
                new_selection_head,
                baseline_text,
                baseline_provided,
                before_text_sha256,
                after_text_sha256,
                base_generation,
                base_chapter_revision,
                base_chapter_sha256,
            )
        }) {
            Ok(event_id) => event_id,
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "record_editor_change_stats skipped due to borrow conflict",
                );
                QString::from("")
            }
        }
    }

    /// Issue #1062 1.3：正文变化交给章节 actor；`force` 边界立即写整章。
    #[allow(clippy::too_many_arguments)]
    fn update_chapter_draft_text(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        session_id: u64,
        text: QString,
        revision: u64,
        sha256: QString,
        base_generation: QString,
        base_revision: u64,
        base_sha256: QString,
        editor_base_revision: u64,
        force: bool,
    ) {
        let (project, volume, chapter, text, sha, base_generation, base_sha) = (
            project_id.to_string(),
            volume_id.to_string(),
            chapter_id.to_string(),
            text.to_string(),
            sha256.to_string(),
            base_generation.to_string(),
            base_sha256.to_string(),
        );
        let _ = self.with_app(|app| {
            app.update_chapter_draft_text(
                &project,
                &volume,
                &chapter,
                session_id,
                &text,
                revision,
                &sha,
                &base_generation,
                base_revision,
                &base_sha,
                editor_base_revision,
                force,
            )
        });
    }

    /// Issue #1062 1.3：项目进入时重放未完成草稿。
    fn restore_project_chapter_drafts(&mut self, project_id: QString) -> u32 {
        let project = project_id.to_string();
        self.with_app(|app| app.restore_project_chapter_drafts(&project))
            .unwrap_or(0)
    }

    /// Issue #1062 1.3：草稿恢复状态轮询。
    fn chapter_draft_restore_status_object(&mut self, project_id: QString) -> QJsonObject {
        let project = project_id.to_string();
        self.with_app(|app| app.chapter_draft_restore_status(&project))
            .unwrap_or_default()
    }
    fn chapter_draft_restore_status(&mut self, project_id: QString) -> QString {
        let result = self.chapter_draft_restore_status_object(project_id);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    /// Issue #1062 1.3：当前章节草稿快照（只读）。
    fn chapter_draft_snapshot_object(
        &mut self,
        project_id: QString,
        chapter_id: QString,
    ) -> QJsonObject {
        let (project, chapter) = (project_id.to_string(), chapter_id.to_string());
        self.with_app(|app| app.chapter_draft_snapshot(&project, &chapter))
            .unwrap_or_default()
    }
    fn chapter_draft_snapshot(&mut self, project_id: QString, chapter_id: QString) -> QString {
        let result = self.chapter_draft_snapshot_object(project_id, chapter_id);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    /// 同步读取统计页 Explorer 缓存快照（JSON 文本；无缓存返回空串）。
    ///
    /// 只读当前 workspace stats writer 的内存缓存，供 QML 在发起后台刷新前先
    /// 展示上次成功结果；不会触发 Core 查询或阻塞等待磁盘。空起止日期表示
    /// 非 custom 预设，与 [`Self::request_writing_stats_explorer`] 的转换一致。
    fn cached_writing_stats_explorer(
        &self,
        preset: QString,
        start_date: QString,
        end_date: QString,
    ) -> QString {
        let preset = preset.to_string();
        let start = start_date.to_string();
        let start = if start.is_empty() { None } else { Some(start) };
        let end = end_date.to_string();
        let end = if end.is_empty() { None } else { Some(end) };
        match self.with_app(|app| {
            app.cached_writing_stats_explorer(&preset, start.as_deref(), end.as_deref())
        }) {
            Ok(Some(json)) => json.into(),
            Ok(None) => QString::default(),
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "cached_writing_stats_explorer skipped due to borrow conflict",
                );
                QString::default()
            }
        }
    }

    /// Issue #935：异步请求统计面板快照（非阻塞，结果走信号回 GUI 线程）。
    fn request_writing_stats_dashboard(
        &mut self,
        request_id: u32,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) {
        match self.with_app(|app| app.request_writing_stats_dashboard(request_id, completion)) {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::WritingStatsDashboardFailed(
                    request_id, message,
                ));
            }
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "request_writing_stats_dashboard skipped due to borrow conflict",
                );
                self.push_event(EditorEvent::WritingStatsDashboardFailed(
                    request_id,
                    "stats backend busy".into(),
                ));
            }
        }
    }

    /// Issue #946：异步请求统计页 Explorer 快照（非阻塞，结果走信号回 GUI 线程）。
    ///
    /// QML 传空字符串表示「该端没有自选日期」（非 custom 预设），这里转成
    /// `Option`；custom 的两端必须都非空，Core 会校验非法参数并报错。
    fn request_writing_stats_explorer(
        &mut self,
        request_id: u32,
        preset: QString,
        start_date: QString,
        end_date: QString,

        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) {
        let start = start_date.to_string();
        let start = if start.is_empty() { None } else { Some(start) };
        let end = end_date.to_string();
        let end = if end.is_empty() { None } else { Some(end) };
        let preset = preset.to_string();
        match self.with_app(|app| {
            app.request_writing_stats_explorer(request_id, preset, start, end, completion)
        }) {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::WritingStatsExplorerFailed(request_id, message));
            }
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "request_writing_stats_explorer skipped due to borrow conflict",
                );
                self.push_event(EditorEvent::WritingStatsExplorerFailed(
                    request_id,
                    "stats backend busy".into(),
                ));
            }
        }
    }

    /// Issue #960：异步请求每日码字日历（非阻塞，结果走信号回 GUI 线程）。
    ///
    /// 与 Explorer 使用同一条串行统计队列；Core 决定每日口径、色阶与覆盖状态，
    /// Qt 只负责定位和绘制。
    fn request_writing_stats_calendar(
        &mut self,
        request_id: u32,
        year: i32,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) {
        match self.with_app(|app| app.request_writing_stats_calendar(request_id, year, completion))
        {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::WritingStatsCalendarFailed(request_id, message));
            }
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "request_writing_stats_calendar skipped due to borrow conflict",
                );
                self.push_event(EditorEvent::WritingStatsCalendarFailed(
                    request_id,
                    "stats backend busy".into(),
                ));
            }
        }
    }

    /// Issue #935：异步请求「实时速度 + 今日汇总」（结果走信号回 GUI 线程）。
    fn request_writing_status(
        &mut self,
        request_id: u32,
        project_id: String,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) {
        match self.with_app(|app| app.request_writing_status(request_id, project_id, completion)) {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::WritingStatusFailed(request_id, message));
            }
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "request_writing_status skipped due to borrow conflict",
                );
                self.push_event(EditorEvent::WritingStatusFailed(
                    request_id,
                    "stats backend busy".into(),
                ));
            }
        }
    }

    fn set_correction_model_path_object(&self, path: QString) -> QJsonObject {
        let result = self.with_app(|app| app.set_correction_model_path(path.to_string()));
        match result {
            Ok(Ok(())) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "configured": true } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn set_correction_model_path(&self, path: QString) -> QString {
        let result = self.set_correction_model_path_object(path);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn pick_correction_model_path_object(&self) -> QJsonObject {
        let Some(selected_path) = FileDialog::new().pick_folder() else {
            return crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "cancelled": true }),
            );
        };

        let result = (|| -> Result<String, String> {
            let path = selected_path
                .canonicalize()
                .map_err(|error| format!("无法解析所选模型目录: {error}"))?;
            if !path.is_dir() {
                return Err("请选择模型资源目录".to_string());
            }
            if !path.join("model.onnx").is_file()
                || !path.join("vocab.txt").is_file()
                || !path.join("tokenizer.json").is_file()
            {
                return Err("模型目录必须包含 model.onnx、vocab.txt 与 tokenizer.json".to_string());
            }
            Ok(path.to_string_lossy().into_owned())
        })();

        match result {
            Ok(path) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "path": path }),
            ),
            Err(message) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "rawError": message }),
            ),
        }
    }
    fn pick_correction_model_path(&self) -> QString {
        let result = self.pick_correction_model_path_object();
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn import_correction_dictionary_object(&self) -> QJsonObject {
        let Some(source_path) = FileDialog::new()
            .add_filter("校对词库 (*.txt)", &["txt"])
            .pick_file()
        else {
            return crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "cancelled": true }),
            );
        };

        let result = self.with_app(|app| {
            let file_name = app.import_correction_dictionary(source_path)?;
            let resources = app.correction_dictionary_resource_status()?;
            Ok::<_, String>((file_name, resources))
        });
        match result {
            Ok(Ok((file_name, resources))) => {
                crate::backend::json_utils::serde_to_qjson_object(serde_json::json!({
                    "success": true,
                    "fileName": file_name,
                    "resources": correction_dictionary_resources_value(resources),
                }))
            }
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "rawError": error.to_string() }),
            ),
        }
    }
    fn import_correction_dictionary(&self) -> QString {
        let result = self.import_correction_dictionary_object();
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn correction_dictionary_status_object(&self) -> QJsonObject {
        match self.with_app(|app| app.correction_dictionary_resource_status()) {
            Ok(Ok(resources)) => {
                crate::backend::json_utils::serde_to_qjson_object(serde_json::json!({
                    "success": true,
                    "resources": correction_dictionary_resources_value(resources),
                }))
            }
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "rawError": error.to_string() }),
            ),
        }
    }
    fn correction_dictionary_status(&self) -> QString {
        let result = self.correction_dictionary_status_object();
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn request_correction_chapter(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        text: QString,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let result = self.with_app(|app| {
            app.request_correction_chapter(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                text.to_string(),
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    error.to_string(),
                ));
            }
        }
    }

    fn request_correction_segment(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        text: QString,
        start_byte: u32,
        end_byte: u32,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let result = self.with_app(|app| {
            app.request_correction_segment(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                text.to_string(),
                start_byte,
                end_byte,
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    error.to_string(),
                ));
            }
        }
    }

    fn request_correction_snapshot(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        text: QString,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let result = self.with_app(|app| {
            app.request_correction_snapshot(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                text.to_string(),
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    error.to_string(),
                ));
            }
        }
    }

    fn request_correction_edits(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        base_revision: u64,
        edits_json: QString,
        text: QString,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let result = self.with_app(|app| {
            app.request_correction_edits(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                base_revision,
                edits_json.to_string(),
                text.to_string(),
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    error.to_string(),
                ));
            }
        }
    }

    fn apply_correction_edits(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        base_revision: u64,
        edits_json: QString,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let _project = project_id.to_string();
        let _chapter = chapter_id.to_string();

        let result = self.with_app(|app| {
            app.request_correction_edits_apply(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                base_revision,
                edits_json.to_string(),
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionEditsApplied(
                    request_id,
                    project_id.to_string(),
                    chapter_id.to_string(),
                    text_revision,
                    false,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionEditsApplied(
                    request_id,
                    project_id.to_string(),
                    chapter_id.to_string(),
                    text_revision,
                    false,
                    error.to_string(),
                ));
            }
        }
    }

    fn release_correction_session(&self, project_id: QString, chapter_id: QString) {
        super::correction_operations::release_correction_queue(
            &project_id.to_string(),
            &chapter_id.to_string(),
        );
        // Issue #1061 复审：离开校对文档时只回收已超过空闲宽限期的 session；
        // 活动扫描持有模型强引用，不会被这里打断。
        if let Some(api) = self.with_app(|app| app.core_api()).ok().flatten() {
            api.note_correction_session_left();
        }
    }

    fn request_correction_pending(
        &mut self,
        request_id: u32,
        project_id: QString,
        chapter_id: QString,
        session_id: u64,
        text_revision: u64,
        text: QString,

        completion: super::correction_operations::CorrectionQueryCallback,
    ) {
        let result = self.with_app(|app| {
            app.request_correction_pending(
                request_id,
                project_id.to_string(),
                chapter_id.to_string(),
                session_id,
                text_revision,
                text.to_string(),
                completion,
            )
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    message,
                ));
            }
            Err(error) => {
                self.push_event(EditorEvent::CorrectionCheckFailed(
                    request_id,
                    text_revision,
                    error.to_string(),
                ));
            }
        }
    }

    fn ignore_correction_object(
        &self,
        project_id: QString,
        chapter_id: QString,
        rule_id: QString,
        original: QString,
        scope: QString,
        text_revision: u64,
        start_byte: u32,
        end_byte: u32,
    ) -> QJsonObject {
        let result = self.with_app(|app| {
            app.ignore_correction(
                project_id.to_string(),
                chapter_id.to_string(),
                rule_id.to_string(),
                original.to_string(),
                scope.to_string(),
                text_revision,
                start_byte,
                end_byte,
            )
        });
        match result {
            Ok(Ok(ignored)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "ignored": ignored } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn ignore_correction(
        &self,
        project_id: QString,
        chapter_id: QString,
        rule_id: QString,
        original: QString,
        scope: QString,
        text_revision: u64,
        start_byte: u32,
        end_byte: u32,
    ) -> QString {
        let result = self.ignore_correction_object(
            project_id,
            chapter_id,
            rule_id,
            original,
            scope,
            text_revision,
            start_byte,
            end_byte,
        );
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn add_correction_dictionary_entry_object(
        &self,
        project_id: QString,
        entry: QString,
    ) -> QJsonObject {
        let result = self.with_app(|app| {
            app.add_correction_dictionary_entry(project_id.to_string(), entry.to_string())
        });
        match result {
            Ok(Ok(added)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "added": added } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn add_correction_dictionary_entry(&self, project_id: QString, entry: QString) -> QString {
        let result = self.add_correction_dictionary_entry_object(project_id, entry);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn add_correction_dictionary_entry_with_kind_object(
        &self,
        project_id: QString,
        entry: QString,
        kind: QString,
    ) -> QJsonObject {
        let kind = match kind.to_string().to_ascii_lowercase().as_str() {
            "person" => writer_core::api::types::CorrectionDictionaryEntryKindDto::Person,
            "place" => writer_core::api::types::CorrectionDictionaryEntryKindDto::Place,
            _ => writer_core::api::types::CorrectionDictionaryEntryKindDto::Term,
        };
        let result = self.with_app(|app| {
            app.add_correction_dictionary_entry_with_kind(
                project_id.to_string(),
                entry.to_string(),
                kind,
            )
        });
        match result {
            Ok(Ok(added)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "added": added } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn add_correction_dictionary_entry_with_kind(
        &self,
        project_id: QString,
        entry: QString,
        kind: QString,
    ) -> QString {
        let result = self.add_correction_dictionary_entry_with_kind_object(project_id, entry, kind);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn add_correction_entity_name_object(
        &self,
        project_id: QString,
        canonical: QString,
        name: QString,
        kind: QString,
    ) -> QJsonObject {
        let kind = match kind.to_string().to_ascii_lowercase().as_str() {
            "misspelling" => writer_core::api::types::CorrectionEntityNameKindDto::Misspelling,
            _ => writer_core::api::types::CorrectionEntityNameKindDto::Alias,
        };
        let result = self.with_app(|app| {
            app.add_correction_entity_name(
                project_id.to_string(),
                canonical.to_string(),
                name.to_string(),
                kind,
            )
        });
        match result {
            Ok(Ok(added)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "added": added } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn add_correction_entity_name(
        &self,
        project_id: QString,
        canonical: QString,
        name: QString,
        kind: QString,
    ) -> QString {
        let result = self.add_correction_entity_name_object(project_id, canonical, name, kind);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn get_correction_entity_names_object(&self, project_id: QString) -> QJsonObject {
        let result = self.with_app(|app| app.get_correction_entity_names(project_id.to_string()));
        match result {
            Ok(Ok(entities)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "entities": entities } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn get_correction_entity_names(&self, project_id: QString) -> QString {
        let result = self.get_correction_entity_names_object(project_id);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn remove_correction_entity_name_object(
        &self,
        project_id: QString,
        canonical: QString,
        name: QString,
    ) -> QJsonObject {
        let result = self.with_app(|app| {
            app.remove_correction_entity_name(
                project_id.to_string(),
                canonical.to_string(),
                name.to_string(),
            )
        });
        match result {
            Ok(Ok(removed)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": true, "data": { "removed": removed } }),
            ),
            Ok(Err(message)) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "CORE_ERROR", "rawError": message }),
            ),
            Err(error) => crate::backend::json_utils::serde_to_qjson_object(
                serde_json::json!({ "success": false, "errorCode": "APP_BUSY", "rawError": error.to_string() }),
            ),
        }
    }
    fn remove_correction_entity_name(
        &self,
        project_id: QString,
        canonical: QString,
        name: QString,
    ) -> QString {
        let result = self.remove_correction_entity_name_object(project_id, canonical, name);
        crate::backend::json_utils::qjson_object_to_json(&result).into()
    }

    fn replay_chapter_proof_object(&self, request_json: QString) -> QString {
        self.with_app(|app| app.replay_chapter_proof_object(request_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }

    fn export_chapter_proof_object(&self, chapter_id: QString, device_id: QString) -> QString {
        self.with_app(|app| app.export_chapter_proof_object(chapter_id, device_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn flush_recent_edits(&self) {
        if self.with_app(|app| app.flush_recent_edits()).is_err() {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "flush_recent_edits skipped due to borrow conflict",
            );
        }
        // Issue #1059：关窗 / 同步屏障时等后台正文保存队列消费完此前全部请求，
        // 避免“只入队未落盘”的最后一笔在该路径上被进程退出吞掉。
        if !chapter_save_queue::drain(std::time::Duration::from_secs(5)) {
            crate::backend::app_backend::debug_error_static(
                "chapter_save_queue",
                "drain_timeout",
                "chapter save queue did not drain before exit",
            );
        }
    }
    fn writing_session_heartbeat(&self) {
        if self
            .with_app(|app| app.writing_session_heartbeat())
            .is_err()
        {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "writing_session_heartbeat skipped due to borrow conflict",
            );
        }
    }
    fn pause_writing_session(&self, reason: QString) {
        let reason = reason.to_string();
        if self
            .with_app(|app| app.pause_writing_session(&reason))
            .is_err()
        {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "pause_writing_session skipped due to borrow conflict",
            );
        }
    }
    fn resume_writing_session(&self) {
        if self.with_app(|app| app.resume_writing_session()).is_err() {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "resume_writing_session skipped due to borrow conflict",
            );
        }
    }
    fn close_writing_session(&self, reason: QString) {
        let reason = reason.to_string();
        if self
            .with_app(|app| app.close_writing_session(&reason))
            .is_err()
        {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "close_writing_session skipped due to borrow conflict",
            );
        }
    }
    fn close_writing_session_and_wait(&self, reason: QString) -> QString {
        let reason = reason.to_string();
        match self.with_app(|app| app.close_writing_session_and_wait(&reason)) {
            Ok(Ok(())) => String::new().into(),
            Ok(Err(error)) => error.into(),
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "editor_backend",
                    "BORROW_CONFLICT",
                    "close_writing_session_and_wait skipped due to borrow conflict",
                );
                "应用后端正忙，写作统计尚未确认保存".to_string().into()
            }
        }
    }
    fn has_selected_chapter(&self) -> bool {
        self.snap().has_selected_chapter
    }
    fn clear_editor_state(&mut self) {
        if self.with_app_mut(|app| app.clear_editor_state()).is_ok() {
            self.push_event(EditorEvent::ClearEditor);
        }
    }
    fn log_qml(&self, level: QString, module: QString, event: QString, message: QString) {
        if self
            .with_app(|app| {
                app.log_qml(
                    &level.to_string(),
                    &module.to_string(),
                    &event.to_string(),
                    &message.to_string(),
                )
            })
            .is_err()
        {
            crate::backend::app_backend::debug_error_static(
                "editor_backend",
                "BORROW_CONFLICT",
                "log_qml skipped due to borrow conflict",
            );
        }
    }
    fn list_registered_actions(&mut self) -> QString {
        self.with_app_mut(|app| app.list_registered_actions())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn execute_action(
        &mut self,
        action_id: QString,
        args_json: QString,
        context_json: QString,
    ) -> QString {
        self.with_app_mut(|app| app.execute_action(action_id, args_json, context_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }

    /// Issue #920：正文段落格式化规则由 Core 持有（`editor::formatting`），
    /// Qt 不再自带一套 JS 正则分段与重组；平台只负责把结果刷新到编辑器并保存。
    fn format_plain_text(&self, text: QString) -> QString {
        let text_str = text.to_string();
        let formatted = writer_core::editor::formatting::format_paragraphs(&text_str);
        QString::from(formatted.as_str())
    }
}
impl qobject::EditorBackend {
    fn flush_events(mut self: Pin<&mut Self>) {
        loop {
            let events = self.rust().drain_events();
            if events.is_empty() {
                break;
            }
            for event in events {
                match event {
                    EditorEvent::SaveStatusChanged => self.as_mut().save_status_changed(),
                    EditorEvent::WordCountChanged => self.as_mut().word_count_changed(),
                    EditorEvent::ErrorOccurred => self.as_mut().error_occurred(),
                    EditorEvent::ClearEditor => self.as_mut().clear_editor(),
                    EditorEvent::WritingStatsDashboardFailed(request_id, message) => self
                        .as_mut()
                        .writing_stats_dashboard_failed(request_id, message.into()),
                    EditorEvent::WritingStatsExplorerFailed(request_id, message) => self
                        .as_mut()
                        .writing_stats_explorer_failed(request_id, message.into()),
                    EditorEvent::WritingStatsCalendarFailed(request_id, message) => self
                        .as_mut()
                        .writing_stats_calendar_failed(request_id, message.into()),
                    EditorEvent::WritingStatusFailed(request_id, message) => self
                        .as_mut()
                        .writing_status_failed(request_id, message.into()),
                    EditorEvent::CorrectionCheckFailed(request_id, text_revision, message) => self
                        .as_mut()
                        .correction_check_failed(request_id, text_revision, message.into()),
                    EditorEvent::CorrectionEditsApplied(
                        request_id,
                        project_id,
                        chapter_id,
                        text_revision,
                        success,
                        message,
                    ) => self.as_mut().correction_edits_applied(
                        request_id,
                        project_id.into(),
                        chapter_id.into(),
                        text_revision,
                        success,
                        message.into(),
                    ),
                    EditorEvent::ChapterSwitchOpen {
                        open_seq,
                        project_id,
                        volume_id,
                        chapter_id,
                    } => self.as_mut().start_chapter_switch_open_worker(
                        open_seq,
                        project_id,
                        volume_id,
                        chapter_id,
                    ),
                    EditorEvent::ChapterSwitchReady {
                        request_id,
                        result_json,
                    } => self
                        .as_mut()
                        .chapter_switch_ready(request_id, result_json.into()),
                    EditorEvent::ChapterSwitchFailed { request_id, reason } => self
                        .as_mut()
                        .chapter_switch_failed(request_id, reason.into()),
                }
            }
        }
    }

    fn start_chapter_switch_open_worker(
        mut self: Pin<&mut Self>,
        open_seq: u64,
        project_id: String,
        volume_id: String,
        chapter_id: String,
    ) {
        let context = match self.rust().with_app(|app| app.chapter_open_context()) {
            Ok(Some(context)) => context,
            Ok(None) => {
                self.as_mut().rust_mut().complete_chapter_switch_open(
                    open_seq,
                    chapter_open_error_json("core api not available"),
                );
                return;
            }
            Err(error) => {
                self.as_mut().rust_mut().complete_chapter_switch_open(
                    open_seq,
                    chapter_open_error_json(&error.to_string()),
                );
                return;
            }
        };
        let thread = self.as_mut().qt_thread();
        let spawned = std::thread::Builder::new()
            .name("sujian-chapter-switch-open".to_string())
            .spawn(move || {
                let (data_root, projects_root, layout) = context;
                let json = chapter_operations::open_chapter_json_for_workspace(
                    &data_root,
                    &projects_root,
                    &layout,
                    &project_id,
                    &volume_id,
                    &chapter_id,
                );
                let queued = thread.queue(move |mut object| {
                    object
                        .as_mut()
                        .rust_mut()
                        .complete_chapter_switch_open(open_seq, json);
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 切章开章结果回投失败：{error}");
                }
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().complete_chapter_switch_open(
                open_seq,
                chapter_open_error_json("failed to spawn chapter open worker"),
            );
        }
    }
    fn save_status(&self) -> qobject::QString {
        from_qstring(self.rust().save_status())
    }
    fn set_save_status(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().set_save_status(to_qstring(&value));
        self.as_mut().flush_events();
    }
    fn word_count(&self) -> i32 {
        self.rust().word_count()
    }
    fn set_word_count(mut self: Pin<&mut Self>, value: i32) {
        self.as_mut().rust_mut().set_word_count(value);
        self.as_mut().flush_events();
    }
    fn error_message(&self) -> qobject::QString {
        from_qstring(self.rust().error_message())
    }
    fn calculate_word_count(mut self: Pin<&mut Self>, text: qobject::QString) {
        self.as_mut()
            .rust_mut()
            .calculate_word_count(to_qstring(&text));
        self.as_mut().flush_events();
    }
    fn format_plain_text(mut self: Pin<&mut Self>, text: qobject::QString) -> qobject::QString {
        let value = self.rust().format_plain_text(to_qstring(&text));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn open_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().open_chapter(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn get_chapter_content(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let value = self.rust().get_chapter_content(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn save_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        content: qobject::QString,
        allow_empty_overwrite: bool,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().save_chapter(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
            to_qstring(&content),
            allow_empty_overwrite,
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn save_chapter_versioned(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        content: qobject::QString,
        allow_empty_overwrite: bool,
        expected_generation: qobject::QString,
        expected_revision: i64,
        expected_content_sha256: qobject::QString,
        base_content: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().save_chapter_versioned(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
            to_qstring(&content),
            allow_empty_overwrite,
            to_qstring(&expected_generation),
            expected_revision,
            to_qstring(&expected_content_sha256),
            to_qstring(&base_content),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn enqueue_chapter_save_versioned(
        mut self: Pin<&mut Self>,
        snapshot_meta_json: qobject::QString,
        content: qobject::QString,
        base_content: qobject::QString,
    ) -> u32 {
        let value = self.as_mut().rust_mut().enqueue_chapter_save_versioned(
            to_qstring(&snapshot_meta_json),
            to_qstring(&content),
            to_qstring(&base_content),
        );
        self.as_mut().flush_events();
        value
    }
    fn poll_chapter_save_result(
        mut self: Pin<&mut Self>,
        request_id: u32,
        current_project_id: qobject::QString,
        current_volume_id: qobject::QString,
        current_chapter_id: qobject::QString,
        current_session_id: u64,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().poll_chapter_save_result(
            request_id,
            to_qstring(&current_project_id),
            to_qstring(&current_volume_id),
            to_qstring(&current_chapter_id),
            current_session_id,
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn wait_chapter_save_result(
        mut self: Pin<&mut Self>,
        request_id: u32,
        timeout_ms: u32,
        current_project_id: qobject::QString,
        current_volume_id: qobject::QString,
        current_chapter_id: qobject::QString,
        current_session_id: u64,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().wait_chapter_save_result(
            request_id,
            timeout_ms,
            to_qstring(&current_project_id),
            to_qstring(&current_volume_id),
            to_qstring(&current_chapter_id),
            current_session_id,
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn abandon_chapter_save_session(mut self: Pin<&mut Self>, session_id: u64) {
        self.as_mut()
            .rust_mut()
            .abandon_chapter_save_session(session_id);
        self.as_mut().flush_events();
    }
    fn read_chapter_version(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().read_chapter_version(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn clear_chapter_content(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().clear_chapter_content(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn record_editor_change_stats(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        cause: qobject::QString,
        inserted_chars: u32,
        deleted_chars: u32,
        changes_json: qobject::QString,
        base_revision: u64,
        new_revision: u64,
        old_selection_anchor: u64,
        old_selection_head: u64,
        new_selection_anchor: u64,
        new_selection_head: u64,
        baseline_text: qobject::QString,
        baseline_provided: bool,
        before_text_sha256: qobject::QString,
        after_text_sha256: qobject::QString,
        editor_session_id: u64,
        base_generation: qobject::QString,
        base_chapter_revision: u64,
        base_chapter_sha256: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().record_editor_change_stats(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
            to_qstring(&cause),
            inserted_chars,
            deleted_chars,
            to_qstring(&changes_json),
            base_revision,
            new_revision,
            old_selection_anchor,
            old_selection_head,
            new_selection_anchor,
            new_selection_head,
            to_qstring(&baseline_text),
            baseline_provided,
            to_qstring(&before_text_sha256),
            to_qstring(&after_text_sha256),
            editor_session_id,
            to_qstring(&base_generation),
            base_chapter_revision,
            to_qstring(&base_chapter_sha256),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn update_chapter_draft_text(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text: qobject::QString,
        revision: u64,
        sha256: qobject::QString,
        base_generation: qobject::QString,
        base_revision: u64,
        base_sha256: qobject::QString,
        editor_base_revision: u64,
        force: bool,
    ) {
        self.as_mut().rust_mut().update_chapter_draft_text(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
            session_id,
            to_qstring(&text),
            revision,
            to_qstring(&sha256),
            to_qstring(&base_generation),
            base_revision,
            to_qstring(&base_sha256),
            editor_base_revision,
            force,
        );
        self.as_mut().flush_events();
    }
    fn restore_project_chapter_drafts(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
    ) -> u32 {
        let value = self
            .as_mut()
            .rust_mut()
            .restore_project_chapter_drafts(to_qstring(&project_id));
        self.as_mut().flush_events();
        value
    }
    fn chapter_draft_restore_status(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .as_mut()
            .rust_mut()
            .chapter_draft_restore_status(to_qstring(&project_id));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn chapter_draft_snapshot(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .as_mut()
            .rust_mut()
            .chapter_draft_snapshot(to_qstring(&project_id), to_qstring(&chapter_id));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn replay_chapter_proof_object(
        mut self: Pin<&mut Self>,
        request_json: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .rust()
            .replay_chapter_proof_object(to_qstring(&request_json));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn export_chapter_proof_object(
        mut self: Pin<&mut Self>,
        chapter_id: qobject::QString,
        device_id: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .rust()
            .export_chapter_proof_object(to_qstring(&chapter_id), to_qstring(&device_id));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn set_correction_model_path(
        mut self: Pin<&mut Self>,
        path: qobject::QString,
    ) -> qobject::QString {
        let value = self.rust().set_correction_model_path(to_qstring(&path));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn pick_correction_model_path(mut self: Pin<&mut Self>) -> qobject::QString {
        let value = self.rust().pick_correction_model_path();
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn import_correction_dictionary(mut self: Pin<&mut Self>) -> qobject::QString {
        let value = self.rust().import_correction_dictionary();
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn correction_dictionary_status(mut self: Pin<&mut Self>) -> qobject::QString {
        let value = self.rust().correction_dictionary_status();
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn release_correction_session(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
    ) {
        self.rust()
            .release_correction_session(to_qstring(&project_id), to_qstring(&chapter_id));
        self.as_mut().flush_events();
    }
    fn ignore_correction(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        rule_id: qobject::QString,
        original: qobject::QString,
        scope: qobject::QString,
        text_revision: u64,
        start_byte: u32,
        end_byte: u32,
    ) -> qobject::QString {
        let value = self.rust().ignore_correction(
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            to_qstring(&rule_id),
            to_qstring(&original),
            to_qstring(&scope),
            text_revision,
            start_byte,
            end_byte,
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn list_correction_ignores(
        self: Pin<&mut Self>,
        project_id: qobject::QString,
    ) -> qobject::QString {
        let result = self
            .rust()
            .with_app(|app| app.list_correction_ignores(to_qstring(&project_id).to_string()));
        from_qstring(correction_ignores_json(result))
    }

    fn remove_correction_ignore(
        self: Pin<&mut Self>,
        project_id: qobject::QString,
        scope: qobject::QString,
        rule_id: qobject::QString,
        original: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app(|app| {
            app.remove_correction_ignore(
                to_qstring(&project_id).to_string(),
                to_qstring(&scope).to_string(),
                to_qstring(&rule_id).to_string(),
                to_qstring(&original).to_string(),
            )
        });
        from_qstring(correction_ignores_json(result))
    }

    fn add_correction_dictionary_entry(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        entry: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .rust()
            .add_correction_dictionary_entry(to_qstring(&project_id), to_qstring(&entry));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn add_correction_dictionary_entry_with_kind(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        entry: qobject::QString,
        kind: qobject::QString,
    ) -> qobject::QString {
        let value = self.rust().add_correction_dictionary_entry_with_kind(
            to_qstring(&project_id),
            to_qstring(&entry),
            to_qstring(&kind),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn add_correction_entity_name(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        canonical: qobject::QString,
        name: qobject::QString,
        kind: qobject::QString,
    ) -> qobject::QString {
        let value = self.rust().add_correction_entity_name(
            to_qstring(&project_id),
            to_qstring(&canonical),
            to_qstring(&name),
            to_qstring(&kind),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn get_correction_entity_names(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .rust()
            .get_correction_entity_names(to_qstring(&project_id));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn remove_correction_entity_name(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        canonical: qobject::QString,
        name: qobject::QString,
    ) -> qobject::QString {
        let value = self.rust().remove_correction_entity_name(
            to_qstring(&project_id),
            to_qstring(&canonical),
            to_qstring(&name),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn flush_recent_edits(mut self: Pin<&mut Self>) {
        self.rust().flush_recent_edits();
        self.as_mut().flush_events();
    }
    fn writing_session_heartbeat(mut self: Pin<&mut Self>) {
        self.rust().writing_session_heartbeat();
        self.as_mut().flush_events();
    }
    fn pause_writing_session(mut self: Pin<&mut Self>, reason: qobject::QString) {
        self.rust().pause_writing_session(to_qstring(&reason));
        self.as_mut().flush_events();
    }
    fn resume_writing_session(mut self: Pin<&mut Self>) {
        self.rust().resume_writing_session();
        self.as_mut().flush_events();
    }
    fn close_writing_session(mut self: Pin<&mut Self>, reason: qobject::QString) {
        self.rust().close_writing_session(to_qstring(&reason));
        self.as_mut().flush_events();
    }
    fn close_writing_session_and_wait(
        mut self: Pin<&mut Self>,
        reason: qobject::QString,
    ) -> qobject::QString {
        let value = self
            .rust()
            .close_writing_session_and_wait(to_qstring(&reason));
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn has_selected_chapter(mut self: Pin<&mut Self>) -> bool {
        let value = self.rust().has_selected_chapter();
        self.as_mut().flush_events();
        value
    }
    fn clear_editor_state(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clear_editor_state();
        self.as_mut().flush_events();
    }
    fn log_qml(
        mut self: Pin<&mut Self>,
        level: qobject::QString,
        module: qobject::QString,
        event: qobject::QString,
        message: qobject::QString,
    ) {
        self.rust().log_qml(
            to_qstring(&level),
            to_qstring(&module),
            to_qstring(&event),
            to_qstring(&message),
        );
        self.as_mut().flush_events();
    }
    fn list_registered_actions(mut self: Pin<&mut Self>) -> qobject::QString {
        let value = self.as_mut().rust_mut().list_registered_actions();
        self.as_mut().flush_events();
        from_qstring(value)
    }
    fn execute_action(
        mut self: Pin<&mut Self>,
        action_id: qobject::QString,
        args_json: qobject::QString,
        context_json: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().execute_action(
            to_qstring(&action_id),
            to_qstring(&args_json),
            to_qstring(&context_json),
        );
        self.as_mut().flush_events();
        from_qstring(value)
    }

    fn sync_editor_session_state(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        editor_revision: i64,
        saved_revision: i64,
        version_installed: bool,
        pending_save_count: u32,
        switch_blocked: bool,
    ) {
        self.as_mut().rust_mut().sync_editor_session_state(
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
            editor_revision,
            saved_revision,
            version_installed,
            pending_save_count,
            switch_blocked,
        );
    }

    fn begin_chapter_switch(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> u32 {
        let status = self.as_mut().rust_mut().begin_chapter_switch(
            request_id,
            to_qstring(&project_id),
            to_qstring(&volume_id),
            to_qstring(&chapter_id),
        );
        self.as_mut().flush_events();
        status
    }

    fn complete_chapter_switch_save(mut self: Pin<&mut Self>, ok: bool) {
        self.as_mut().rust_mut().complete_chapter_switch_save(ok);
        self.as_mut().flush_events();
    }

    fn cached_writing_stats_explorer(
        mut self: Pin<&mut Self>,
        preset: qobject::QString,
        start_date: qobject::QString,
        end_date: qobject::QString,
    ) -> qobject::QString {
        let value = self.as_mut().rust_mut().cached_writing_stats_explorer(
            to_qstring(&preset),
            to_qstring(&start_date),
            to_qstring(&end_date),
        );
        from_qstring(value)
    }

    fn request_writing_stats_dashboard(mut self: Pin<&mut Self>, request_id: u32) {
        let thread = self.as_mut().qt_thread();
        let completion: crate::backend::stats_writer::StatsQueryCallback =
            Box::new(move |request_id, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object
                            .as_mut()
                            .writing_stats_dashboard_ready(request_id, json.into()),
                        Err(message) => object
                            .as_mut()
                            .writing_stats_dashboard_failed(request_id, message.into()),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 统计面板回投失败：{error}");
                }
            });
        self.as_mut()
            .rust_mut()
            .request_writing_stats_dashboard(request_id, completion);
        self.as_mut().flush_events();
    }

    fn request_writing_stats_explorer(
        mut self: Pin<&mut Self>,
        request_id: u32,
        preset: qobject::QString,
        start_date: qobject::QString,
        end_date: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: crate::backend::stats_writer::StatsQueryCallback =
            Box::new(move |request_id, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object
                            .as_mut()
                            .writing_stats_explorer_ready(request_id, json.into()),
                        Err(message) => object
                            .as_mut()
                            .writing_stats_explorer_failed(request_id, message.into()),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 统计 Explorer 回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_writing_stats_explorer(
            request_id,
            to_qstring(&preset),
            to_qstring(&start_date),
            to_qstring(&end_date),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_writing_stats_calendar(mut self: Pin<&mut Self>, request_id: u32, year: i32) {
        let thread = self.as_mut().qt_thread();
        let completion: crate::backend::stats_writer::StatsQueryCallback =
            Box::new(move |request_id, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object
                            .as_mut()
                            .writing_stats_calendar_ready(request_id, json.into()),
                        Err(message) => object
                            .as_mut()
                            .writing_stats_calendar_failed(request_id, message.into()),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 统计日历回投失败：{error}");
                }
            });
        self.as_mut()
            .rust_mut()
            .request_writing_stats_calendar(request_id, year, completion);
        self.as_mut().flush_events();
    }

    fn request_writing_status(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: crate::backend::stats_writer::StatsQueryCallback =
            Box::new(move |request_id, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object
                            .as_mut()
                            .writing_status_ready(request_id, json.into()),
                        Err(message) => object
                            .as_mut()
                            .writing_status_failed(request_id, message.into()),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 写作状态回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_writing_status(
            request_id,
            String::from(&project_id),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_correction_chapter(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        text: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object.as_mut().correction_check_ready(
                            request_id,
                            text_revision,
                            json.into(),
                        ),
                        Err(message) => object.as_mut().correction_check_failed(
                            request_id,
                            text_revision,
                            message.into(),
                        ),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错结果回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_correction_chapter(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            to_qstring(&text),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_correction_segment(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        text: qobject::QString,
        start_byte: u32,
        end_byte: u32,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object.as_mut().correction_check_ready(
                            request_id,
                            text_revision,
                            json.into(),
                        ),
                        Err(message) => object.as_mut().correction_check_failed(
                            request_id,
                            text_revision,
                            message.into(),
                        ),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错结果回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_correction_segment(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            to_qstring(&text),
            start_byte,
            end_byte,
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_correction_snapshot(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        text: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object.as_mut().correction_check_ready(
                            request_id,
                            text_revision,
                            json.into(),
                        ),
                        Err(message) => object.as_mut().correction_check_failed(
                            request_id,
                            text_revision,
                            message.into(),
                        ),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错结果回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_correction_snapshot(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            to_qstring(&text),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_correction_edits(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        base_revision: u64,
        edits_json: qobject::QString,
        text: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object.as_mut().correction_check_ready(
                            request_id,
                            text_revision,
                            json.into(),
                        ),
                        Err(message) => object.as_mut().correction_check_failed(
                            request_id,
                            text_revision,
                            message.into(),
                        ),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错结果回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_correction_edits(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            base_revision,
            to_qstring(&edits_json),
            to_qstring(&text),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn request_correction_pending(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        text: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let queued = thread.queue(move |mut object| {
                    match result {
                        Ok(json) => object.as_mut().correction_check_ready(
                            request_id,
                            text_revision,
                            json.into(),
                        ),
                        Err(message) => object.as_mut().correction_check_failed(
                            request_id,
                            text_revision,
                            message.into(),
                        ),
                    }
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错结果回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().request_correction_pending(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            to_qstring(&text),
            completion,
        );
        self.as_mut().flush_events();
    }

    fn apply_correction_edits(
        mut self: Pin<&mut Self>,
        request_id: u32,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        session_id: u64,
        text_revision: u64,
        base_revision: u64,
        edits_json: qobject::QString,
    ) {
        let thread = self.as_mut().qt_thread();
        let project = project_id.clone();
        let chapter = chapter_id.clone();
        let completion: super::correction_operations::CorrectionQueryCallback =
            Box::new(move |request_id, text_revision, result| {
                let project = project.clone();
                let chapter = chapter.clone();
                let queued = thread.queue(move |mut object| {
                    let (success, message) = match result {
                        Ok(json) => (true, json),
                        Err(message) => (false, message),
                    };
                    object.as_mut().correction_edits_applied(
                        request_id,
                        project.clone(),
                        chapter.clone(),
                        text_revision,
                        success,
                        message.into(),
                    );
                    object.as_mut().flush_events();
                });
                if let Err(error) = queued {
                    log::debug!("[editor] 纠错应用回投失败：{error}");
                }
            });
        self.as_mut().rust_mut().apply_correction_edits(
            request_id,
            to_qstring(&project_id),
            to_qstring(&chapter_id),
            session_id,
            text_revision,
            base_revision,
            to_qstring(&edits_json),
            completion,
        );
        self.as_mut().flush_events();
    }
}

impl AppBackend {
    // Included inside impl AppBackend from app_backend.rs.
    // Deprecated compatibility methods for this Linux backend domain.

    // AppBackend::set_save_status
    pub(crate) fn set_save_status(&mut self, status: QString) {
        self.current_save_status = status.to_string();
    }

    // AppBackend::set_word_count
    pub(crate) fn set_word_count(&mut self, count: i32) {
        self.current_word_count = count;
    }

    // AppBackend::list_registered_actions
    pub(crate) fn list_registered_actions(&mut self) -> QString {
        if let Some(api) = self.core_api() {
            match api.list_registered_actions() {
                Ok(actions) => {
                    let json = serde_json::to_string(&actions).unwrap_or_else(|_| "[]".to_string());
                    json.into()
                }
                Err(_) => "[]".into(),
            }
        } else {
            "[]".into()
        }
    }

    // AppBackend::execute_action
    pub(crate) fn execute_action(
        &mut self,
        action_id: QString,
        args_json: QString,
        context_json: QString,
    ) -> QString {
        if let Some(api) = self.core_api() {
            match api.execute_action_ext(
                &action_id.to_string(),
                &args_json.to_string(),
                &context_json.to_string(),
            ) {
                Ok(result) => {
                    let json = serde_json::to_string(&result).unwrap_or_else(|_| "{}".to_string());
                    json.into()
                }
                Err(e) => writer_core::api::ResultEnvelope::<()>::error(
                    writer_core::api::WriterError::Io(e.to_string()),
                )
                .to_json_string()
                .into(),
            }
        } else {
            writer_core::api::ResultEnvelope::<()>::error(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .to_json_string()
            .into()
        }
    }

    // AppBackend::clear_editor_state
    pub(crate) fn clear_editor_state(&mut self) {
        self.selected_chapter_id = None;
    }

    // AppBackend::set_error
    pub(crate) fn set_error(&mut self, msg: &str) {
        self.current_error_message = msg.to_string();
    }

    // AppBackend::calculate_word_count
    pub(crate) fn calculate_word_count(&mut self, text: QString) {
        let text_str = text.to_string();
        let count = if let Some(api) = self.core_api() {
            api.calculate_word_count(&text_str) as i32
        } else {
            writer_core::chapter::calculate_word_count(&text_str) as i32
        };
        self.set_word_count(count);
    }
}

fn correction_ignores_json<T: serde::Serialize>(
    result: Result<Result<T, String>, crate::backend::AppBorrowError>,
) -> QString {
    let envelope = match result {
        Ok(Ok(data)) => serde_json::json!({ "success": true, "data": data }),
        Ok(Err(_)) => serde_json::json!({ "success": false, "errorCode": "CORE_ERROR" }),
        Err(_) => serde_json::json!({ "success": false, "errorCode": "APP_BUSY" }),
    };
    envelope.to_string().into()
}
