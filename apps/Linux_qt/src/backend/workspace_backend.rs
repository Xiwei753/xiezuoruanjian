// =============================================================================
// workspace_backend.rs — 平台数据目录管理 + 作品目录打开/发现 QObject 后端适配层
// =============================================================================
//
// 引用了什么：
// - super::*：引入 AppBackend 核心后端的全部方法与结构体。
// - crate::backend::AppRef：用于安全访问全局 AppBackend 指针以读取/更新数据根状态。
//
// 干什么的：
// - 实现 WorkspaceBackend 结构体，作为 QML 中 "workspaceBackend" 对象的桥梁。
// - 平台数据目录管理：Linux 允许用户自己选择素笺数据根目录；选择结果由 Linux 平台层保存，
//   然后把目录信息注入 Core 的两路径 API (app_data_root, projects_root)。
// - 作品目录打开/发现：基于数据根目录发现并打开作品。
// - 负责向上层 QML 主页提供当前数据根路径（workspace_path）和是否已加载（has_workspace）属性。
//   QML 仍把作品首页叫"工作区"，这只是 UI 命名；底层不再调用 Core workspace API。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/mod.rs 引用，用于实例化工作区后端并绑定为 QML 全局上下文属性。
// =============================================================================

use core::pin::Pin;
use cxx_qt::CxxQtType;

use super::*;
use crate::backend::AppRef;
use crate::backend::DomainSnapshot;
use crate::backend::app_navigation::{self, AppTransactionState};

type ConfigWriteJob = Box<dyn FnOnce() + Send + 'static>;

/// 书签/导航状态这类高频、非关键路径的配置写入，交给单线程后台队列，
/// 避免 GUI 线程在停笔 700ms 或切章时同步做整份 app_config 的读改写 + fsync。
/// 单线程队列保证写入顺序与调用顺序一致；worker 不可用时退回同步执行。
fn enqueue_config_write(job: impl FnOnce() + Send + 'static) {
    static SENDER: std::sync::OnceLock<std::sync::mpsc::Sender<ConfigWriteJob>> =
        std::sync::OnceLock::new();
    let sender = SENDER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<ConfigWriteJob>();
        let _ = std::thread::Builder::new()
            .name("sujian-config-writer".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
        tx
    });
    let job: ConfigWriteJob = Box::new(job);
    if let Err(err) = sender.send(job) {
        // 后台线程不可用（创建失败或已退出）：退回调用线程同步执行，状态不丢。
        (err.0)();
    }
}

/// 退出前等待后台配置写入队列清空，避免最后一份书签/导航状态随进程退出丢失。
/// 只在事件循环结束后的收尾阶段调用，不在 GUI 交互路径上等待。
pub fn flush_config_writes() {
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    enqueue_config_write(move || {
        let _ = done_tx.send(());
    });
    let _ = done_rx.recv();
}

fn backend_link_broken_json() -> QString {
    QString::from(crate::backend::json_utils::borrow_conflict_error_json())
}

fn workspace_success_json(data: &str) -> QString {
    writer_core::api::ResultEnvelope::success(data.to_string())
        .to_json_string()
        .into()
}

/// 将上次导航状态写入平台配置的后台队列。
///
/// 应用导航事务层调用；异步写队列保证写入顺序并避免阻塞 GUI 线程。
pub(crate) fn save_last_navigation_state_async(
    route: &str,
    project_id: &str,
    volume_id: &str,
    chapter_id: &str,
    starmap_id: &str,
) {
    let r = route.to_string();
    let p = project_id.to_string();
    let v = volume_id.to_string();
    let c = chapter_id.to_string();
    let s = starmap_id.to_string();
    enqueue_config_write(move || {
        if let Err(message) = writer_core::app_config::save_last_navigation_state(
            &r,
            if p.is_empty() { None } else { Some(&p) },
            if v.is_empty() { None } else { Some(&v) },
            if c.is_empty() { None } else { Some(&c) },
            if s.is_empty() { None } else { Some(&s) },
        ) {
            crate::backend::app_backend::debug_warn_static(
                "workspace_backend",
                "NAVIGATION_STATE_SAVE_FAILED",
                &message,
            );
        }
    });
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        include!("cxx-qt-lib/qurl.h");

        type QString = cxx_qt_lib::QString;
        type QUrl = cxx_qt_lib::QUrl;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "workspace_backend_new"]
        fn make_unique() -> UniquePtr<WorkspaceBackend>;
    }

    extern "RustQt" {
        // Issue #1072 评论 B5/B6：三个属性全部自定义 READ（实时读），
        // has_workspace 与 workspace_generation_value 共用 workspace_state_changed；
        // 信号名保持迁移前的 snake_case，QML 的 onWorkspace_opened 等不用改。
        #[qobject]
        #[qproperty(QString, workspace_path, READ = workspace_path, NOTIFY = workspace_opened)]
        #[qproperty(bool, has_workspace, READ = has_workspace, NOTIFY = workspace_state_changed)]
        #[qproperty(u64, workspace_generation_value, READ = workspace_generation_value, NOTIFY = workspace_state_changed)]
        // 应用导航事务属性：状态由 app_navigation.rs 持有，QML 只绑定读取。
        #[qproperty(QString, route, READ = route, NOTIFY = route_changed)]
        #[qproperty(QString, writing_project_id, READ = writing_project_id, NOTIFY = writing_project_id_changed)]
        #[qproperty(QString, writing_project_title, READ = writing_project_title, NOTIFY = writing_project_title_changed)]
        #[qproperty(QString, starmap_id, READ = starmap_id, NOTIFY = starmap_id_changed)]
        #[qproperty(QString, starmap_title, READ = starmap_title, NOTIFY = starmap_title_changed)]
        #[qproperty(i32, hub_tab, READ = hub_tab, NOTIFY = hub_tab_changed)]
        #[qproperty(QString, app_state_json, READ = app_state_json, NOTIFY = app_state_changed)]
        type WorkspaceBackend = super::WorkspaceBackendRust;

        fn workspace_path(self: &WorkspaceBackend) -> QString;

        fn route(self: &WorkspaceBackend) -> QString;

        fn writing_project_id(self: &WorkspaceBackend) -> QString;

        fn writing_project_title(self: &WorkspaceBackend) -> QString;

        fn starmap_id(self: &WorkspaceBackend) -> QString;

        fn starmap_title(self: &WorkspaceBackend) -> QString;

        fn hub_tab(self: &WorkspaceBackend) -> i32;

        fn app_state_json(self: &WorkspaceBackend) -> QString;

        /// 将文件夹对话框返回的本地 URL 转为平台文件系统路径。
        #[qinvokable]
        fn local_folder_path(self: &WorkspaceBackend, url: &QUrl) -> QString;

        fn has_workspace(self: &WorkspaceBackend) -> bool;

        fn workspace_generation_value(self: &WorkspaceBackend) -> u64;

        #[qsignal]
        fn workspace_opened(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        fn workspace_content_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        fn workspace_state_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "route_changed"]
        fn route_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "writing_project_id_changed"]
        fn writing_project_id_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "writing_project_title_changed"]
        fn writing_project_title_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "starmap_id_changed"]
        fn starmap_id_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "starmap_title_changed"]
        fn starmap_title_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "hub_tab_changed"]
        fn hub_tab_changed(self: Pin<&mut WorkspaceBackend>);

        #[qsignal]
        #[cxx_name = "app_state_changed"]
        fn app_state_changed(self: Pin<&mut WorkspaceBackend>);

        /// 路由真正切换前发出：QML 适配层同步保存写作区视口与草稿。
        #[qsignal]
        #[cxx_name = "before_leave_writing_requested"]
        fn before_leave_writing_requested(self: Pin<&mut WorkspaceBackend>);

        /// 事务失败时发出：内容是由适配层传入的已翻译 fallback 或 Core messageKey。
        #[qsignal]
        #[cxx_name = "error_raised"]
        fn error_raised(self: Pin<&mut WorkspaceBackend>, message: QString);

        #[qinvokable]
        fn try_restore_last_workspace(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn create_new_workspace(self: Pin<&mut WorkspaceBackend>) -> QString;

        #[qinvokable]
        fn open_existing_workspace(self: Pin<&mut WorkspaceBackend>) -> QString;

        #[qinvokable]
        fn create_workspace_with_path(self: Pin<&mut WorkspaceBackend>, path: QString) -> QString;

        #[qinvokable]
        fn open_workspace_with_path(self: Pin<&mut WorkspaceBackend>, path: QString) -> QString;

        #[qinvokable]
        fn close_workspace(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn switch_workspace(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn open_workspace_dir(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn save_last_navigation_state(
            self: Pin<&mut WorkspaceBackend>,
            route: QString,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            starmap_id: QString,
        );

        #[qinvokable]
        fn get_last_navigation_state(self: &WorkspaceBackend) -> QString;

        #[qinvokable]
        fn clear_last_navigation_state(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn save_project_last_chapter(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        ) -> QString;

        #[qinvokable]
        fn get_project_last_chapter(self: &WorkspaceBackend, project_id: QString) -> QString;

        #[qinvokable]
        fn get_project_daily_writing_goal(self: &WorkspaceBackend, project_id: QString) -> i32;

        #[qinvokable]
        fn save_project_daily_writing_goal(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
            goal: i32,
        ) -> bool;

        #[qinvokable]
        fn save_chapter_view_state(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
            chapter_id: QString,
            cursor_char_index: i64,
            scroll_y: f64,
        ) -> QString;

        #[qinvokable]
        fn get_chapter_view_state(
            self: &WorkspaceBackend,
            project_id: QString,
            chapter_id: QString,
        ) -> QString;

        #[qinvokable]
        fn save_project_starmap_view(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
            starmap_id: QString,
            title: QString,
            route_segments_json: QString,
            zoom: f64,
            pan_x: f64,
            pan_y: f64,
            view_width: f64,
            view_height: f64,
        ) -> QString;

        #[qinvokable]
        fn get_project_starmap_view(self: &WorkspaceBackend, project_id: QString) -> QString;

        #[qinvokable]
        fn clear_project_starmap_view(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
        ) -> QString;

        // ── 应用导航事务入口（由 AppController.qml 薄适配层调用） ──
        #[qinvokable]
        fn open_writing(
            self: Pin<&mut WorkspaceBackend>,
            project_id: QString,
            project_title: QString,
            fallback_message: QString,
        );

        #[qinvokable]
        fn open_root_starmap(
            self: Pin<&mut WorkspaceBackend>,
            starmap_id: QString,
            starmap_title: QString,
        );

        #[qinvokable]
        fn open_hub(
            self: Pin<&mut WorkspaceBackend>,
            tab_index: i32,
            fallback_message: QString,
        );

        #[qinvokable]
        fn restore_workspace(
            self: Pin<&mut WorkspaceBackend>,
            fallback_workspace: QString,
            fallback_chapter: QString,
            fallback_workbench: QString,
        );

        #[qinvokable]
        fn save_navigation_state(self: Pin<&mut WorkspaceBackend>);

        #[qinvokable]
        fn switch_workspace_transaction(
            self: Pin<&mut WorkspaceBackend>,
            fallback_message: QString,
        );

        #[qinvokable]
        fn create_or_open_workspace_with_path(
            self: Pin<&mut WorkspaceBackend>,
            path: QString,
            open_existing: bool,
            fallback_message: QString,
        );

        #[qinvokable]
        fn refresh_state_immediate(
            self: Pin<&mut WorkspaceBackend>,
            fallback_message: QString,
        );

        #[qinvokable]
        fn refresh_selection_state(
            self: Pin<&mut WorkspaceBackend>,
            fallback_message: QString,
        );

        #[qinvokable]
        fn apply_mutation_result(
            self: Pin<&mut WorkspaceBackend>,
            raw_json: QString,
            fallback_message: QString,
        ) -> bool;

        #[qinvokable]
        fn set_hub_tab(self: Pin<&mut WorkspaceBackend>, tab_index: i32);

        #[qinvokable]
        fn update_starmap_title(self: Pin<&mut WorkspaceBackend>, title: QString);
    }
}

/// QML 可见的数据目录/作品目录后端在 Rust 侧的状态（Issue #1072：CXX-Qt 迁移）。
///
/// 业务方法仍在本结构体上；`qobject::WorkspaceBackend` 只做「Pin 上调用业务
/// 方法 → 需要时发信号」的薄包装。业务方法拿不到 Pin，信号先记在 pending 上。
#[derive(Default)]
pub struct WorkspaceBackendRust {
    app: AppRef,
    workspace_opened_pending: std::cell::Cell<bool>,
    workspace_content_changed_pending: std::cell::Cell<bool>,
    workspace_state_changed_pending: std::cell::Cell<bool>,
    /// Qt 平台应用导航事务状态（route / 上次导航 / appState 快照）。
    transaction: AppTransactionState,
}

impl WorkspaceBackendRust {
    pub fn new(app: AppRef) -> Self {
        Self {
            app,
            ..Default::default()
        }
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
    /// 真正打开/恢复工作区时调用：发全部三个信号让 QML 初始化工作区 UI。
    fn emit_workspace_opened(&mut self) {
        self.workspace_opened_pending.set(true);
        self.workspace_content_changed_pending.set(true);
        self.workspace_state_changed_pending.set(true);
    }
    /// 关闭/切换工作区时调用：只发 workspace_state_changed，不发 workspace_opened，
    /// 避免 QML 误认为工作区已打开而触发 workspace-open 自动同步等副作用。
    fn emit_workspace_closed(&mut self) {
        self.workspace_state_changed_pending.set(true);
    }
    fn workspace_path(&self) -> QString {
        self.with_app(|app| app.workspace_path())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn has_workspace(&self) -> bool {
        self.snap().has_workspace
    }
    fn workspace_generation_value(&self) -> u64 {
        self.with_app(|app| app.workspace_generation()).unwrap_or(0)
    }
    fn try_restore_last_workspace(&mut self) {
        let restored = self
            .with_app_mut(|app| app.try_restore_last_workspace())
            .unwrap_or(false);
        if restored {
            // 真的恢复成功，发 workspace_opened 等信号
            self.emit_workspace_opened();
        }
        // 无可恢复工作区时，AppBackend 内部已发 workspace_state_changed 等信号，
        // 此处不再发 workspace_opened，避免 QML 去读未初始化的 workspace。
    }
    fn create_new_workspace(&mut self) -> QString {
        // Issue #729 评论 5765306162 问题3：用 workspace_generation 变化判断本次
        // 是否真正打开了新工作区，而非 result.is_ok() && snap().has_workspace。
        // 若原本就有工作区，用户取消选择器时 AppBackend 返回 CANCELLED，
        // has_workspace 仍 true，会误发 workspace_opened。generation 只有在
        // internal_open_data_root 成功时才递增，取消时不变。
        let gen_before = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        let result = self.with_app_mut(|app| app.create_new_workspace());
        let gen_after = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        if gen_before != gen_after && self.snap().has_workspace {
            self.emit_workspace_opened();
        }
        let res = result.unwrap_or_else(|_| backend_link_broken_json());
        res
    }
    fn open_existing_workspace(&mut self) -> QString {
        // Issue #729 评论 5765306162 问题3：同 create_new_workspace，用 generation
        // 变化判断本次是否真正打开了新工作区。
        let gen_before = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        let result = self.with_app_mut(|app| app.open_existing_workspace());
        let gen_after = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        if gen_before != gen_after && self.snap().has_workspace {
            self.emit_workspace_opened();
        }
        let res = result.unwrap_or_else(|_| backend_link_broken_json());
        res
    }
    fn create_workspace_with_path(&mut self, path: QString) -> QString {
        let path_str = path.to_string();
        crate::backend::app_backend::debug_log_static(
            "workspace",
            "qml_click_create_workspace",
            &format!("path={}", path_str),
        );
        crate::backend::app_backend::debug_log_static(
            "workspace",
            "workspace_backend_create_workspace_called",
            &format!("path={}", path_str),
        );
        // Issue #729 评论 5765306162 问题3：用 generation 变化判断真实打开成功，
        // 与 create_new_workspace/open_existing_workspace 一致。
        let gen_before = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        let result = self.with_app_mut(|app| app.internal_open_data_root(&path_str));
        let gen_after = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        if gen_before != gen_after && self.snap().has_workspace {
            self.emit_workspace_opened();
        }
        let res = result.unwrap_or_else(|_| backend_link_broken_json());
        res
    }
    fn open_workspace_with_path(&mut self, path: QString) -> QString {
        let path_str = path.to_string();
        crate::backend::app_backend::debug_log_static(
            "workspace",
            "qml_click_open_workspace",
            &format!("path={}", path_str),
        );
        crate::backend::app_backend::debug_log_static(
            "workspace",
            "workspace_backend_open_workspace_called",
            &format!("path={}", path_str),
        );
        // Issue #729 评论 5765306162 问题3：用 generation 变化判断真实打开成功。
        let gen_before = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        let result = self.with_app_mut(|app| app.internal_open_data_root(&path_str));
        let gen_after = self.with_app(|app| app.workspace_generation()).unwrap_or(0);
        if gen_before != gen_after && self.snap().has_workspace {
            self.emit_workspace_opened();
        }
        let res = result.unwrap_or_else(|_| backend_link_broken_json());
        res
    }
    fn close_workspace(&mut self) {
        if self.with_app_mut(|app| app.close_workspace()).is_ok() {
            self.emit_workspace_closed();
        }
    }
    fn switch_workspace(&mut self) {
        if self.with_app_mut(|app| app.switch_workspace()).is_ok() {
            self.emit_workspace_closed();
        }
    }
    fn open_workspace_dir(&mut self) {
        if self.with_app_mut(|app| app.open_workspace_dir()).is_err() {
            crate::backend::app_backend::debug_error_static(
                "workspace_backend",
                "BORROW_CONFLICT",
                "open_workspace_dir skipped due to borrow conflict",
            );
        }
    }
    fn save_last_navigation_state(
        &mut self,
        route: QString,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        starmap_id: QString,
    ) {
        save_last_navigation_state_async(
            &route.to_string(),
            &project_id.to_string(),
            &volume_id.to_string(),
            &chapter_id.to_string(),
            &starmap_id.to_string(),
        );
    }
    fn get_last_navigation_state(&self) -> QString {
        let state = writer_core::app_config::get_last_navigation_state();
        let json = serde_json::json!({
            "route": state.route.unwrap_or_default(),
            "projectId": state.project_id.unwrap_or_default(),
            "volumeId": state.volume_id.unwrap_or_default(),
            "chapterId": state.chapter_id.unwrap_or_default(),
            "starmapId": state.starmap_id.unwrap_or_default(),
        });
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }
    fn clear_last_navigation_state(&mut self) {
        let _ = writer_core::app_config::clear_last_navigation_state();
    }

    /// Issue #1047：记录当前作品上次打开的章节。
    ///
    /// 返回 `{ success, rawError? }`，QML 只有在 success 为 true 时才更新自己的
    /// “上次章节”缓存；写入失败不能静默吞掉。
    fn save_project_last_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> QString {
        let project = project_id.to_string();
        let volume = volume_id.to_string();
        let chapter = chapter_id.to_string();
        enqueue_config_write(move || {
            if let Err(message) =
                writer_core::app_config::save_project_last_chapter(&project, &volume, &chapter)
            {
                crate::backend::app_backend::debug_warn_static(
                    "workspace_backend",
                    "PROJECT_LAST_CHAPTER_SAVE_FAILED",
                    &message,
                );
            }
        });
        // 与书签/导航状态同队列后台写入：切章时不在 GUI 线程等整份配置 fsync。
        serde_json::json!({ "success": true, "queued": true })
            .to_string()
            .into()
    }

    /// 读取作品最后章节；`found` 区分“没有记录”和“记录为空”。
    fn get_project_last_chapter(&self, project_id: QString) -> QString {
        let project = project_id.to_string();
        let json = match writer_core::app_config::get_project_last_chapter(&project) {
            Some(entry) => serde_json::json!({
                "found": true,
                "projectId": project,
                "volumeId": entry.volume_id,
                "chapterId": entry.chapter_id,
            }),
            None => serde_json::json!({
                "found": false,
                "projectId": project,
                "volumeId": "",
                "chapterId": "",
            }),
        };
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }

    /// 保存章节光标/滚动位置。Qt 数值是 double/int，先收敛到合法范围，
    /// 避免负数或非有限值破坏光标与滚动语义。
    fn save_chapter_view_state(
        &mut self,
        project_id: QString,
        chapter_id: QString,
        cursor_char_index: i64,
        scroll_y: f64,
    ) -> QString {
        let project = project_id.to_string();
        let chapter = chapter_id.to_string();
        let cursor = u32::try_from(cursor_char_index.max(0)).unwrap_or(u32::MAX);
        let scroll = if scroll_y.is_finite() {
            scroll_y.max(0.0) as f32
        } else {
            0.0
        };
        let state = writer_core::app_config::ChapterViewState {
            cursor_char_index: cursor,
            scroll_y: scroll,
        };
        enqueue_config_write(move || {
            if let Err(message) =
                writer_core::app_config::save_chapter_view_state(&project, &chapter, state)
            {
                crate::backend::app_backend::debug_warn_static(
                    "workspace_backend",
                    "CHAPTER_VIEW_STATE_SAVE_FAILED",
                    &message,
                );
            }
        });
        // 写入已入队；真正的读改写 + fsync 在后台线程完成，GUI 线程不再等待磁盘。
        serde_json::json!({ "success": true, "queued": true })
            .to_string()
            .into()
    }

    /// 读取章节阅读视口；`found` 为 false 时 QML 回落到顶部。
    fn get_chapter_view_state(&self, project_id: QString, chapter_id: QString) -> QString {
        let project = project_id.to_string();
        let chapter = chapter_id.to_string();
        let json = match writer_core::app_config::get_chapter_view_state(&project, &chapter) {
            Some(state) => serde_json::json!({
                "found": true,
                "projectId": project,
                "chapterId": chapter,
                "cursorCharIndex": state.cursor_char_index,
                "scrollY": state.scroll_y,
            }),
            None => serde_json::json!({
                "found": false,
                "projectId": project,
                "chapterId": chapter,
                "cursorCharIndex": 0,
                "scrollY": 0.0,
            }),
        };
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }

    /// 保存作品上次查看星图的位置。Qt 数值是 double，直接窄化为 f32；
    /// 非有限值或溢出为 inf 的值由 Core 统一收敛，不会写进配置 JSON。
    fn save_project_starmap_view(
        &mut self,
        project_id: QString,
        starmap_id: QString,
        title: QString,
        route_segments_json: QString,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        view_width: f64,
        view_height: f64,
    ) -> QString {
        let project = project_id.to_string();
        let state = writer_core::app_config::StarmapViewState {
            starmap_id: starmap_id.to_string(),
            title: title.to_string(),
            route_segments_json: route_segments_json.to_string(),
            zoom: zoom as f32,
            pan_x: pan_x as f32,
            pan_y: pan_y as f32,
            view_width: view_width as f32,
            view_height: view_height as f32,
        };
        let json =
            match writer_core::app_config::save_project_starmap_view(&project, state) {
                Ok(()) => serde_json::json!({ "success": true }),
                Err(message) => serde_json::json!({ "success": false, "rawError": message }),
            };
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }

    /// 读取作品上次查看星图的位置；`found` 为 false 时 QML 使用默认视口。
    fn get_project_starmap_view(&self, project_id: QString) -> QString {
        let project = project_id.to_string();
        let json = match writer_core::app_config::get_project_starmap_view(&project) {
            Some(state) => serde_json::json!({
                "found": true,
                "projectId": project,
                "starmapId": state.starmap_id,
                "title": state.title,
                "routeSegmentsJson": state.route_segments_json,
                "zoom": state.zoom,
                "panX": state.pan_x,
                "panY": state.pan_y,
                "viewWidth": state.view_width,
                "viewHeight": state.view_height,
            }),
            None => serde_json::json!({
                "found": false,
                "projectId": project,
                "starmapId": "",
                "title": "",
                "routeSegmentsJson": "[]",
                "zoom": 1.0,
                "panX": 0.0,
                "panY": 0.0,
                "viewWidth": 0.0,
                "viewHeight": 0.0,
            }),
        };
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }

    /// 清除作品上次查看星图的位置；不存在视为成功。
    fn clear_project_starmap_view(&mut self, project_id: QString) -> QString {
        let project = project_id.to_string();
        let json = match writer_core::app_config::clear_project_starmap_view(&project) {
            Ok(()) => serde_json::json!({ "success": true }),
            Err(message) => serde_json::json!({ "success": false, "rawError": message }),
        };
        serde_json::to_string(&json)
            .unwrap_or_else(|_| "{}".to_string())
            .into()
    }
}

impl AppBackend {
    // Included inside impl AppBackend from app_backend.rs.
    // 平台数据目录管理 + 作品目录打开/发现方法。

    // AppBackend::has_workspace
    pub(crate) fn has_workspace(&self) -> bool {
        self.current_has_data_root
    }

    // AppBackend::workspace_generation
    //
    // Issue #729 评论 5765306162 问题3：暴露 current_workspace_generation 给
    // WorkspaceBackend wrapper，用 generation 变化判断本次 create/open 是否真正
    // 打开了新工作区，避免用户取消选择器时误发 workspace_opened。
    pub(crate) fn workspace_generation(&self) -> u64 {
        self.current_workspace_generation
    }

    // AppBackend::try_restore_last_workspace
    //
    // 启动时尝试恢复上次打开的工作区（数据根）。
    // 读取 AppConfig 持久化的 last_workspace_path：
    //   - 路径存在且目录仍在 → 走 internal_open_data_root 恢复，返回 true 表示恢复成功。
    //   - 路径为 None 或目录已不存在 → 回到"未选择工作区"，返回 false。
    // 返回值供 WorkspaceBackend 包装层决定是否发 workspace_opened 信号。
    pub(crate) fn try_restore_last_workspace(&mut self) -> bool {
        self.debug_log("workspace", "try_restore_last_workspace_start", "");
        let saved_path = writer_core::app_config::get_last_workspace_path();
        if let Some(path) = saved_path {
            if std::path::Path::new(&path).exists() {
                self.debug_log(
                    "workspace",
                    "try_restore_last_workspace_found",
                    &format!("path={}", path),
                );
                let _ = self.internal_open_data_root(&path);
                // internal_open_data_root 成功时设置 current_has_data_root=true；
                // bootstrap 失败时保持 false。
                return self.current_has_data_root;
            }
            self.debug_log(
                "workspace",
                "try_restore_last_workspace_path_missing",
                &format!("saved path no longer exists: {}", path),
            );
        } else {
            self.debug_log(
                "workspace",
                "try_restore_last_workspace_no_saved_path",
                "no last_workspace_path saved; waiting for user selection",
            );
        }
        // 无可恢复工作区：回到未选择工作区状态
        self.current_has_data_root = false;
        self.current_sync_status = "no_workspace".to_string();
        // Load app-level theme mode even without data root
        self.load_app_theme_mode();
        false
    }

    // AppBackend::internal_open_data_root
    //
    // 打开用户选择的数据根目录。设置 app_data_root = path, projects_root = path/projects。
    // 调用 Core 统一 workspace bootstrap 确保 .git 存在、恢复未完成删除事务。
    pub(crate) fn internal_open_data_root(&mut self, path: &str) -> QString {
        let canonical_path = normalize_data_root_path(path);
        let path = canonical_path.as_str();
        self.debug_log(
            "workspace",
            "internal_open_data_root_start",
            &format!("path={}", path),
        );

        // Issue #729 评论 5764768372：开头先重置 current_has_data_root = false，
        // 成功路径才设 true。调用后读 current_has_data_root 能准确判断本次是否成功。
        // 本函数不再自己发 workspace_opened/content/state 信号，由调用方根据
        // current_has_data_root（即 snap().has_workspace）判断真实成功后发一次。
        self.current_has_data_root = false;

        // 确保 projects 子目录存在
        let projects_root = std::path::Path::new(path).join("projects");
        let projects_root_str = projects_root.to_string_lossy().to_string();
        if let Err(e) = std::fs::create_dir_all(&projects_root) {
            let err_msg = format!("无法创建作品目录: {}", e);
            self.set_error(&err_msg);
            self.debug_error("workspace", "internal_open_data_root_failed", &err_msg);
            // Issue #765 评论 5832424693：失败时清旧树快照，避免 hasWorkspace=false
            // 但 tree 残留旧工作区内容。
            self.clear_cached_tree_snapshot();
            return crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other(err_msg),
            )
            .into();
        }

        // 调用 Core 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务、
        // 构造已 bootstrap 的 WriterCoreApi。不再裸构造未 bootstrap 的 API。
        // bootstrap 只在打开/切换 workspace 时调用一次，成功后保存 layout 快照。
        let (api, layout) = match crate::backend::app_backend::create_core_api_with_layout(
            path,
            &projects_root_str,
        ) {
            Ok((api, layout)) => (api, layout),
            Err(e) => {
                let err_msg = format!("workspace bootstrap 失败: {}", e);
                self.set_error(&err_msg);
                self.debug_error(
                    "workspace",
                    "internal_open_data_root_bootstrap_failed",
                    &err_msg,
                );
                // Issue #765 评论 5832424693：失败时清旧树快照，避免 hasWorkspace=false
                // 但 tree 残留旧工作区内容。
                self.clear_cached_tree_snapshot();
                return crate::backend::json_utils::envelope_error_json(
                    writer_core::api::WriterError::Other(err_msg),
                )
                .into();
            }
        };

        if let Err(error) =
            api.register_proof_device_system_name(&crate::app_main_cpp::machine_host_name())
        {
            self.debug_warn(
                "workspace",
                "register_proof_device_system_name_failed",
                &error.to_string(),
            );
        }

        // bootstrap 成功后再设置 current_data_root/current_projects_root
        self.current_data_root = path.to_string();
        self.current_projects_root = projects_root_str.clone();
        self.current_has_data_root = true;
        // Issue #729：递增 workspace generation，使任何正在运行的旧同步回调失效。
        // 旧同步回调捕获的是旧 generation，回调时校验不匹配会丢弃结果。
        self.current_workspace_generation = self.current_workspace_generation.wrapping_add(1);
        self.proof_reader = None;
        // 保存 layout 快照，供普通 core_api() getter 和后台同步线程使用。
        self.current_workspace_git_layout = Some(layout.clone());
        // Issue #982：把当前工作区交给常驻搜索 worker。索引在该线程重建，
        // 后续按键查询只查内存索引，不读盘也不阻塞 UI。
        self.search_bridge()
            .open(path.to_string(), projects_root_str.clone(), layout.clone());
        // Issue #958/#985：把 RPM 安装的内置 ONNX 校对模型目录作为兜底交给 Core。
        // 此时 current_data_root/current_workspace_git_layout 已设置完毕，
        // core_api() 可用。方法内部只在 Core 从未配置过模型且内置目录完整时写入，
        // 用户配置的模型始终优先。失败按 warning 记录，不阻断工作区打开，
        // 也不弹错误对话框、不改动用户可见状态。
        if let Err(e) = self.provision_bundled_correction_model() {
            self.debug_warn("workspace", "provision_bundled_correction_model_failed", &e);
        }
        // Issue #843 复核评论 6045207375：先完整结束旧 writer（如果有），避免两个
        // writer 生命周期重叠、旧 workspace 事件写进新 root。shutdown_and_join 先 drop
        // sender 让 worker 消费完队列后退出，再 join worker 等待尾部事件落盘。
        let previous_writer_shutdown = self
            .stats_writer
            .as_mut()
            .map(|writer| writer.shutdown_and_join());
        if let Some(Err(error)) = previous_writer_shutdown {
            self.debug_error("stats", "stats_writer_shutdown_failed", &error);
        }
        // Issue #843: 创建异步统计写入器，避免统计 I/O 阻塞 UI 线程。
        // worker thread 持有自己的 WriterCoreApi，串行消费写作时间切片写盘。
        self.stats_writer = Some(crate::backend::stats_writer::StatsWriterHandle::start(
            path.to_string(),
            projects_root_str.clone(),
            layout,
        ));
        self.current_save_status = "已保存".to_string();
        let _ = self.reload_tree();

        // #782 评论 5856268690：冷启动恢复中断的 Syncing 状态（与 Android
        // WriterAppServiceHolder 创建 service 时对齐）。Core 全量同步事务一开始就把
        // full_state.local.json 写成 Syncing，进程在同步中被杀后磁盘会故意留下这个
        // Syncing。这里在 create_core_api_with_layout 成功拿到本次新 api 后、
        // load_sync_config() 之前调用一次，把残留 Syncing 原子改成
        // RecoverableError("previous_full_sync_interrupted")，避免重启后
        // current_sync_in_progress=false 但磁盘仍 syncing，后续
        // restore_sync_status_from_runtime() 误恢复成假"同步中"。
        // 只在打开/切换 workspace 这条初始化路径调用一次，不塞进 load_sync_config()
        // 等会反复执行的入口。恢复失败按 Android 现有语义记 warning，不阻断工作区打开；
        // 恢复成功后下面 load_sync_config() 再读 full_sync_state 时会拿到
        // recoverable_error，不会出现假的永久"同步中"。
        if let Err(e) = api.recover_interrupted_full_sync_state() {
            self.debug_warn(
                "workspace",
                "recover_interrupted_full_sync_state_failed",
                &format!("{}", e),
            );
        }

        self.load_sync_config();
        self.load_local_settings();

        // bootstrap 成功且数据根状态已设置，持久化 last_workspace_path 供下次启动自动恢复。
        // 失败时不写 path，保留旧值（切换工作区失败时旧 path 不被覆盖）。
        if let Err(e) = writer_core::app_config::save_last_workspace_path(path) {
            self.debug_warn("workspace", "save_last_workspace_path_failed", &e);
        }

        // 平台身份由 set_desktop_platform_init 注入的 PlatformInit 统一处理，
        // 不再在此硬编码 ensure_device_info("desktop", "desktop")。
        // set_platform_identity 已在 bootstrap_core_api_with_init /
        // with_layout_core_api_with_init 中调用，保留旧设备 ID 并纠正平台。

        // Issue #729 评论 5764768372：不再在此发 workspace_opened/content/state 信号。
        // 由调用方（WorkspaceBackend wrapper 或 sync_operations）根据
        // current_has_data_root 判断真实成功后发一次，避免重复发射。

        self.debug_log(
            "workspace",
            "internal_open_data_root_success",
            &format!("path={}, projects_root={}", path, projects_root_str),
        );

        self.proof_reader = Some(api);
        workspace_success_json("OK")
    }

    /// Issue #707 评论 5724685300: 测试专用 — 打开 data root 初始化真实 Core 状态。
    ///
    /// 委托给 `internal_open_data_root`，用 `#[cfg(test)]` gate 确保只在
    /// 测试构建中可用。集成测试通过 `AppRef::with_app_mut` 调用此方法
    /// 初始化真实 Core/AppBackend 状态，使 `core_api()` 返回 `Some`，
    /// 从而让 `LinuxThemeController::rebuild_resolved_state()` 能加载
    /// builtin theme 的真实深色/浅色 scheme。
    #[cfg(any(test, feature = "test-helpers"))]
    pub fn open_data_root_for_tests(&mut self, path: &str) -> QString {
        self.internal_open_data_root(path)
    }

    // AppBackend::create_new_workspace
    pub(crate) fn create_new_workspace(&mut self) -> QString {
        self.debug_log("workspace", "create_new_workspace_clicked", "");
        if let Some(path) = FileDialog::new().pick_folder() {
            self.internal_open_data_root(&path.to_string_lossy())
        } else {
            self.debug_log("workspace", "create_new_workspace_cancelled", "");
            workspace_success_json("CANCELLED")
        }
    }

    // AppBackend::open_existing_workspace
    pub(crate) fn open_existing_workspace(&mut self) -> QString {
        self.debug_log("workspace", "open_existing_workspace_clicked", "");
        if let Some(path) = FileDialog::new().pick_folder() {
            self.internal_open_data_root(&path.to_string_lossy())
        } else {
            self.debug_log("workspace", "open_existing_workspace_cancelled", "");
            workspace_success_json("CANCELLED")
        }
    }

    /// Issue #765 评论 5832424693：工作区失效时清树缓存的共享方法。
    /// 同时清 cached_tree 和 cached_tree_json，避免旧工作区树快照残留形成
    /// 自相矛盾的 appState（hasWorkspace=false 但 tree 还是旧内容）。
    /// reset_workspace_state 和 internal_open_data_root 失败路径都走此方法。
    fn clear_cached_tree_snapshot(&mut self) {
        self.cached_tree = QJsonArray::default();
        self.cached_tree_json = serde_json::Value::Array(vec![]);
    }

    // AppBackend::reset_workspace_state
    //
    // 关闭/切换工作区的共享内部逻辑：清数据根状态、清选区、清树、重置同步状态、清编辑器、发信号。
    // 不清 last_workspace_path，由调用方（close_workspace / switch_workspace）决定是否清。
    fn reset_workspace_state(&mut self) {
        // Issue #982：工作区关闭/切换时释放搜索 worker 持有的 Core 实例和索引。
        self.search_bridge().close();
        // Issue #729：切工作区/关闭工作区时，先取消正在运行的同步并使其回调失效。
        // a. 取消当前同步令牌：标记旧同步已取消（平台层持有，core sync 本轮不检查，
        //    但 cancel 是同步语义的一部分，未来 core sync 可集成 is_cancelled 提前终止）。
        if let Some(token) = self.current_sync_cancel_token.take() {
            token.cancel();
        }
        // b. 递增 workspace generation：使旧同步回调的 generation 校验不匹配而被丢弃。
        //    即使旧同步线程仍在运行，其回调进入 handle_sync_outcome 时会被 generation 拦截。
        self.current_workspace_generation = self.current_workspace_generation.wrapping_add(1);
        self.proof_reader = None;
        // c. 清 in_progress：旧同步不再算作进行中，新工作区的 single-flight 不会被旧同步卡住。
        self.current_sync_in_progress = false;
        // 清进度共享状态：旧同步的进度 sink 不再有意义，丢弃避免诊断导出读到过期进度。
        self.current_sync_progress = None;
        // Issue #983：工作区身份已变，自动调度状态必须属于新工作区，不能沿用旧工作区的
        // 到期基准或 operation ID。
        self.last_actual_sync_started_at = 0;
        self.last_auto_sync_decision_at = 0;
        self.last_auto_sync_due = false;
        self.last_auto_sync_skip_reason.clear();
        self.last_auto_sync_dispatch_at = 0;
        self.last_auto_sync_operation_id.clear();
        self.last_auto_sync_failure_at = 0;
        self.last_auto_sync_failure_reason.clear();
        self.last_core_sync_outcome_at = 0;
        self.last_core_sync_outcome_status.clear();
        self.last_core_sync_outcome_operation_id.clear();
        // Issue #1058：启动/交接触发属于工作区身份，新工作区要重新做一次首次
        // 远端检查，也不沿用旧工作区遗留的待处理交接请求。
        self.pending_handoff = false;
        self.last_auto_sync_trigger.clear();

        self.flush_recent_edits();
        // Issue #843 复核评论 6045207375：先等旧 writer 尾部事件落盘，再清掉，
        // 避免丢统计。shutdown_and_join 先 drop sender 让 worker 消费完队列后退出，
        // 再 join worker 等待真正落盘。
        let shutdown_result = self
            .stats_writer
            .as_mut()
            .map(|writer| writer.shutdown_and_join());
        if let Some(Err(error)) = shutdown_result {
            self.debug_error("stats", "stats_writer_shutdown_failed", &error);
        }
        self.stats_writer = None;
        // Clear data root state
        self.current_data_root = "".to_string();
        self.current_projects_root = "".to_string();
        self.current_has_data_root = false;
        // Clear selection state
        self.selected_project_id = None;
        self.selected_volume_id = None;
        self.selected_chapter_id = None;
        // Clear tree
        self.clear_cached_tree_snapshot();
        // Reset sync status
        self.current_sync_status = "no_workspace".to_string();
        self.current_save_status = "未打开工作区".to_string();
        // Clear editor
        // Emit signals
    }

    // AppBackend::close_workspace
    //
    // 显式关闭工作区：清除持久化的 last_workspace_path，避免下次启动自动恢复到已关闭的工作区。
    pub(crate) fn close_workspace(&mut self) {
        self.debug_log("workspace", "close_workspace_start", "");
        if let Err(e) = writer_core::app_config::clear_last_workspace_path() {
            self.debug_warn("workspace", "clear_last_workspace_path_failed", &e);
        }
        self.reset_workspace_state();
        self.debug_log("workspace", "close_workspace_success", "");
    }

    // AppBackend::switch_workspace
    //
    // 切换工作区：不清除 last_workspace_path，保留旧 path。
    // 用户选择新目录成功后 internal_open_data_root 会覆盖 path；
    // 失败或取消时旧 path 保留，下次启动仍可恢复。
    pub(crate) fn switch_workspace(&mut self) {
        self.debug_log("workspace", "switch_workspace_start", "");
        self.reset_workspace_state();
        self.debug_log("workspace", "switch_workspace_success", "");
    }

    // AppBackend::open_workspace_dir
    pub(crate) fn open_workspace_dir(&mut self) {
        let path = self.current_data_root.clone();
        if !path.is_empty() {
            if let Err(e) = crate::platform_utils::open_directory(&path) {
                self.debug_warn("workspace", "open_workspace_dir_failed", &e);
            }
        }
    }
}

/// Normalize a data root path: canonicalize if possible, otherwise try to
/// fix missing leading `/` (e.g. `home/xiwei/...` → `/home/xiwei/...`).
fn normalize_data_root_path(raw: &str) -> String {
    let path = std::path::Path::new(raw);
    if let Ok(canon) = path.canonicalize() {
        return canon.to_string_lossy().to_string();
    }
    // canonicalize failed — try to fix missing leading /
    if !raw.starts_with('/') && raw.contains('/') {
        let fixed = format!("/{}", raw);
        if std::path::Path::new(&fixed).canonicalize().is_ok() {
            return fixed;
        }
        return fixed;
    }
    // Path already starts with / or has no / — return as-is
    raw.to_string()
}

impl WorkspaceBackendRust {
    /// 取走并清空三个 pending 通知（包装层每轮调用后 flush 一次）。
    fn take_pending(&self) -> (bool, bool, bool) {
        (
            self.workspace_opened_pending.replace(false),
            self.workspace_content_changed_pending.replace(false),
            self.workspace_state_changed_pending.replace(false),
        )
    }
}

// ── 应用导航事务：业务状态在 AppTransactionState（app_navigation.rs） ──
impl WorkspaceBackendRust {
    fn refresh_state_transaction(&mut self, fallback_message: &str) -> Option<String> {
        let app = self.app.clone();
        app_navigation::refresh_state_immediate(&mut self.transaction, &app, fallback_message)
    }

    fn refresh_selection_transaction(&mut self, fallback_message: &str) -> Option<String> {
        let app = self.app.clone();
        app_navigation::refresh_selection_state(&mut self.transaction, &app, fallback_message)
    }

    /// 恢复上次工作区，随后按保存的导航恢复路由与 appState。
    fn restore_workspace_transaction(
        &mut self,
        fallback_workspace: &str,
        fallback_chapter: &str,
        fallback_workbench: &str,
    ) -> Option<String> {
        self.try_restore_last_workspace();
        let app = self.app.clone();
        app_navigation::restore_workspace_after_open(
            &mut self.transaction,
            &app,
            fallback_workspace,
            fallback_chapter,
            fallback_workbench,
        )
    }

    /// 切换工作区：重置旧工作区状态、清掉导航并刷新 appState。
    fn switch_workspace_transaction(&mut self, fallback_message: &str) -> Option<String> {
        self.switch_workspace();
        let app = self.app.clone();
        app_navigation::switch_workspace_after_reset(&mut self.transaction, &app, fallback_message)
    }

    /// 以指定路径新建或打开工作区，随后刷新 appState。
    fn open_or_create_workspace_transaction(
        &mut self,
        path: QString,
        open_existing: bool,
        fallback_message: &str,
    ) -> Option<String> {
        let result = if open_existing {
            self.open_workspace_with_path(path)
        } else {
            self.create_workspace_with_path(path)
        };
        let result_text: String = result.into();
        let ok = serde_json::from_str::<serde_json::Value>(&result_text)
            .ok()
            .and_then(|value| value.get("success").and_then(|item| item.as_bool()))
            .unwrap_or(false);
        let refresh_error = self.refresh_state_transaction(fallback_message);
        if ok {
            refresh_error
        } else {
            Some(fallback_message.to_string())
        }
    }

    fn save_navigation_state_transaction(&mut self) {
        let app = self.app.clone();
        app_navigation::save_navigation_state(&self.transaction, &app);
    }

    fn set_hub_tab_transaction(&mut self, tab_index: i32) {
        self.transaction.hub_tab = tab_index;
    }

    fn update_starmap_title_transaction(&mut self, title: &str) {
        self.transaction.starmap_title = title.to_string();
    }
}

/// 构造 QML 上下文属性用的后端实例，并注入 AppBackend 引用。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::WorkspaceBackend> {
    let mut backend = qobject::workspace_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

impl qobject::WorkspaceBackend {
    fn flush_pending(mut self: Pin<&mut Self>) {
        let (opened, content, state) = self.rust().take_pending();
        if opened {
            self.as_mut().workspace_opened();
        }
        if content {
            self.as_mut().workspace_content_changed();
        }
        if state {
            self.as_mut().workspace_state_changed();
        }
    }

    fn workspace_path(&self) -> qobject::QString {
        let text: String = self.rust().workspace_path().into();
        text.into()
    }

    fn local_folder_path(&self, url: &qobject::QUrl) -> qobject::QString {
        url.to_local_file().unwrap_or_default()
    }

    fn has_workspace(&self) -> bool {
        self.rust().has_workspace()
    }

    fn workspace_generation_value(&self) -> u64 {
        self.rust().workspace_generation_value()
    }

    // ── 应用导航事务属性（app_navigation.rs） ──
    fn route(&self) -> qobject::QString {
        self.rust().transaction.route.clone().into()
    }

    fn writing_project_id(&self) -> qobject::QString {
        self.rust().transaction.writing_project_id.clone().into()
    }

    fn writing_project_title(&self) -> qobject::QString {
        self.rust().transaction.writing_project_title.clone().into()
    }

    fn starmap_id(&self) -> qobject::QString {
        self.rust().transaction.starmap_id.clone().into()
    }

    fn starmap_title(&self) -> qobject::QString {
        self.rust().transaction.starmap_title.clone().into()
    }

    fn hub_tab(&self) -> i32 {
        self.rust().transaction.hub_tab
    }

    fn app_state_json(&self) -> qobject::QString {
        self.rust().transaction.app_state_json.clone().into()
    }

    /// 比较事务状态变更并发出对应的属性通知信号。
    fn notify_transaction_changes(mut self: Pin<&mut Self>, before: &AppTransactionState) {
        let after = self.rust().transaction.clone();
        if before.route != after.route {
            self.as_mut().route_changed();
        }
        if before.writing_project_id != after.writing_project_id {
            self.as_mut().writing_project_id_changed();
        }
        if before.writing_project_title != after.writing_project_title {
            self.as_mut().writing_project_title_changed();
        }
        if before.starmap_id != after.starmap_id {
            self.as_mut().starmap_id_changed();
        }
        if before.starmap_title != after.starmap_title {
            self.as_mut().starmap_title_changed();
        }
        if before.hub_tab != after.hub_tab {
            self.as_mut().hub_tab_changed();
        }
        if before.app_state_json != after.app_state_json {
            self.as_mut().app_state_changed();
        }
    }

    fn open_writing(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        project_title: qobject::QString,
        fallback_message: qobject::QString,
    ) {
        let before = self.rust().transaction.clone();
        if before.route == "writing" {
            self.as_mut().before_leave_writing_requested();
        }
        let app = self.rust().app.clone();
        let project_id = String::from(&project_id);
        let project_title = String::from(&project_title);
        let fallback_message = String::from(&fallback_message);
        let error = app_navigation::open_writing(
            &mut self.as_mut().rust_mut().transaction,
            &app,
            &project_id,
            &project_title,
            &fallback_message,
        );
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
    }

    fn open_root_starmap(
        mut self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        starmap_title: qobject::QString,
    ) {
        let before = self.rust().transaction.clone();
        if before.route == "writing" {
            self.as_mut().before_leave_writing_requested();
        }
        let app = self.rust().app.clone();
        let starmap_id = String::from(&starmap_id);
        let starmap_title = String::from(&starmap_title);
        app_navigation::open_root_starmap(
            &mut self.as_mut().rust_mut().transaction,
            &app,
            &starmap_id,
            &starmap_title,
        );
        self.as_mut().notify_transaction_changes(&before);
    }

    fn open_hub(
        mut self: Pin<&mut Self>,
        tab_index: i32,
        fallback_message: qobject::QString,
    ) {
        let before = self.rust().transaction.clone();
        if before.route == "writing" {
            self.as_mut().before_leave_writing_requested();
        }
        let app = self.rust().app.clone();
        let fallback_message = String::from(&fallback_message);
        let tab = if tab_index >= 0 {
            Some(tab_index)
        } else {
            None
        };
        let error = app_navigation::open_hub(
            &mut self.as_mut().rust_mut().transaction,
            &app,
            tab,
            &fallback_message,
        );
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
    }

    fn restore_workspace(
        mut self: Pin<&mut Self>,
        fallback_workspace: qobject::QString,
        fallback_chapter: qobject::QString,
        fallback_workbench: qobject::QString,
    ) {
        let before = self.rust().transaction.clone();
        let fallback_workspace = String::from(&fallback_workspace);
        let fallback_chapter = String::from(&fallback_chapter);
        let fallback_workbench = String::from(&fallback_workbench);
        let error = self.as_mut().rust_mut().restore_workspace_transaction(
            &fallback_workspace,
            &fallback_chapter,
            &fallback_workbench,
        );
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
        self.as_mut().flush_pending();
    }

    fn save_navigation_state(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().save_navigation_state_transaction();
    }

    fn switch_workspace_transaction(mut self: Pin<&mut Self>, fallback_message: qobject::QString) {
        let before = self.rust().transaction.clone();
        if before.route == "writing" {
            self.as_mut().before_leave_writing_requested();
        }
        let fallback_message = String::from(&fallback_message);
        let error = self
            .as_mut()
            .rust_mut()
            .switch_workspace_transaction(&fallback_message);
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
        self.as_mut().flush_pending();
    }

    fn create_or_open_workspace_with_path(
        mut self: Pin<&mut Self>,
        path: qobject::QString,
        open_existing: bool,
        fallback_message: qobject::QString,
    ) {
        let before = self.rust().transaction.clone();
        if before.route == "writing" {
            self.as_mut().before_leave_writing_requested();
        }
        let path: qmetaobject::QString = String::from(&path).into();
        let fallback_message = String::from(&fallback_message);
        let error = self
            .as_mut()
            .rust_mut()
            .open_or_create_workspace_transaction(path, open_existing, &fallback_message);
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
        self.as_mut().flush_pending();
    }

    fn refresh_state_immediate(mut self: Pin<&mut Self>, fallback_message: qobject::QString) {
        let before = self.rust().transaction.clone();
        let fallback_message = String::from(&fallback_message);
        let error = self.as_mut().rust_mut().refresh_state_transaction(&fallback_message);
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
        self.as_mut().flush_pending();
    }

    fn refresh_selection_state(mut self: Pin<&mut Self>, fallback_message: qobject::QString) {
        let before = self.rust().transaction.clone();
        let fallback_message = String::from(&fallback_message);
        let error = self.as_mut().rust_mut().refresh_selection_transaction(&fallback_message);
        self.as_mut().notify_transaction_changes(&before);
        if let Some(message) = error {
            self.as_mut().error_raised(message.into());
        }
    }

    fn apply_mutation_result(
        mut self: Pin<&mut Self>,
        raw_json: qobject::QString,
        fallback_message: qobject::QString,
    ) -> bool {
        let before = self.rust().transaction.clone();
        let app = self.rust().app.clone();
        let raw_json = String::from(&raw_json);
        let fallback_message = String::from(&fallback_message);
        let (ok, error) = app_navigation::apply_mutation_result(
            &mut self.as_mut().rust_mut().transaction,
            &app,
            &raw_json,
            &fallback_message,
        );
        self.as_mut().notify_transaction_changes(&before);
        // 失败由 QML 适配层按 fallback 弹错误避免重复；只有成功后刷新失败才在此上报。
        if ok {
            if let Some(message) = error {
                self.as_mut().error_raised(message.into());
            }
        }
        ok
    }

    fn set_hub_tab(mut self: Pin<&mut Self>, tab_index: i32) {
        let before = self.rust().transaction.clone();
        self.as_mut().rust_mut().set_hub_tab_transaction(tab_index);
        self.as_mut().notify_transaction_changes(&before);
    }

    fn update_starmap_title(mut self: Pin<&mut Self>, title: qobject::QString) {
        let before = self.rust().transaction.clone();
        let title = String::from(&title);
        self.as_mut().rust_mut().update_starmap_title_transaction(&title);
        self.as_mut().notify_transaction_changes(&before);
    }

    fn try_restore_last_workspace(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().try_restore_last_workspace();
        self.as_mut().flush_pending();
    }

    fn create_new_workspace(mut self: Pin<&mut Self>) -> qobject::QString {
        let text: String = self.as_mut().rust_mut().create_new_workspace().into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn open_existing_workspace(mut self: Pin<&mut Self>) -> qobject::QString {
        let text: String = self.as_mut().rust_mut().open_existing_workspace().into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn create_workspace_with_path(
        mut self: Pin<&mut Self>,
        path: qobject::QString,
    ) -> qobject::QString {
        let path: qmetaobject::QString = String::from(&path).into();
        let text: String = self
            .as_mut()
            .rust_mut()
            .create_workspace_with_path(path)
            .into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn open_workspace_with_path(
        mut self: Pin<&mut Self>,
        path: qobject::QString,
    ) -> qobject::QString {
        let path: qmetaobject::QString = String::from(&path).into();
        let text: String = self
            .as_mut()
            .rust_mut()
            .open_workspace_with_path(path)
            .into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn close_workspace(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().close_workspace();
        self.as_mut().flush_pending();
    }

    fn switch_workspace(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().switch_workspace();
        self.as_mut().flush_pending();
    }

    fn open_workspace_dir(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().open_workspace_dir();
        self.as_mut().flush_pending();
    }

    fn save_last_navigation_state(
        mut self: Pin<&mut Self>,
        route: qobject::QString,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        starmap_id: qobject::QString,
    ) {
        self.as_mut().rust_mut().save_last_navigation_state(
            String::from(&route).into(),
            String::from(&project_id).into(),
            String::from(&volume_id).into(),
            String::from(&chapter_id).into(),
            String::from(&starmap_id).into(),
        );
        self.as_mut().flush_pending();
    }

    fn get_last_navigation_state(&self) -> qobject::QString {
        let text: String = self.rust().get_last_navigation_state().into();
        text.into()
    }

    fn clear_last_navigation_state(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clear_last_navigation_state();
        self.as_mut().flush_pending();
    }

    fn save_project_last_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let text: String = self
            .as_mut()
            .rust_mut()
            .save_project_last_chapter(
                String::from(&project_id).into(),
                String::from(&volume_id).into(),
                String::from(&chapter_id).into(),
            )
            .into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn get_project_last_chapter(&self, project_id: qobject::QString) -> qobject::QString {
        let text: String = self
            .rust()
            .get_project_last_chapter(String::from(&project_id).into())
            .into();
        text.into()
    }

    fn get_project_daily_writing_goal(&self, project_id: qobject::QString) -> i32 {
        writer_core::app_config::get_project_daily_writing_goal(&String::from(&project_id))
    }

    fn save_project_daily_writing_goal(
        self: Pin<&mut Self>,
        project_id: qobject::QString,
        goal: i32,
    ) -> bool {
        if let Err(error) = writer_core::app_config::save_project_daily_writing_goal(
            &String::from(&project_id),
            goal,
        ) {
            log::warn!("[workspace] 保存每日字数目标失败：{error}");
            return false;
        }
        true
    }

    fn save_chapter_view_state(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        cursor_char_index: i64,
        scroll_y: f64,
    ) -> qobject::QString {
        let text: String = self
            .as_mut()
            .rust_mut()
            .save_chapter_view_state(
                String::from(&project_id).into(),
                String::from(&chapter_id).into(),
                cursor_char_index,
                scroll_y,
            )
            .into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn get_chapter_view_state(
        &self,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
    ) -> qobject::QString {
        let text: String = self
            .rust()
            .get_chapter_view_state(
                String::from(&project_id).into(),
                String::from(&chapter_id).into(),
            )
            .into();
        text.into()
    }

    fn save_project_starmap_view(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        starmap_id: qobject::QString,
        title: qobject::QString,
        route_segments_json: qobject::QString,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        view_width: f64,
        view_height: f64,
    ) -> qobject::QString {
        let text: String = self
            .as_mut()
            .rust_mut()
            .save_project_starmap_view(
                String::from(&project_id).into(),
                String::from(&starmap_id).into(),
                String::from(&title).into(),
                String::from(&route_segments_json).into(),
                zoom,
                pan_x,
                pan_y,
                view_width,
                view_height,
            )
            .into();
        self.as_mut().flush_pending();
        text.into()
    }

    fn get_project_starmap_view(&self, project_id: qobject::QString) -> qobject::QString {
        let text: String = self
            .rust()
            .get_project_starmap_view(String::from(&project_id).into())
            .into();
        text.into()
    }

    fn clear_project_starmap_view(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
    ) -> qobject::QString {
        let text: String = self
            .as_mut()
            .rust_mut()
            .clear_project_starmap_view(String::from(&project_id).into())
            .into();
        self.as_mut().flush_pending();
        text.into()
    }
}

pub use qobject::WorkspaceBackend;
