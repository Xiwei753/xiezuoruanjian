// =============================================================================
// settings_backend.rs — 应用配置与用户偏好领域 QObject 后端适配层
// =============================================================================
//
// 引用了什么：
// - super::*：引入 AppBackend 核心后端的全部方法与结构体。
// - crate::backend::AppRef：用于安全访问全局 AppBackend 指针以读取/更新本地/同步设置状态。
//
// 干什么的：
// - 实现 SettingsBackend 结构体，作为 QML 中 "settingsBackend" 对象的桥梁。
// - 维护并对外公开与设置 schema 强类型匹配的 Qt 属性，如字号、行距、自动保存延迟、首行缩进宽度和内置主题。
// - 支持对本地不随云端同步的本地设置（LocalSettingsDto，如侧边栏 sidebar 宽度、打字动画开关）以及自动随网络同步的全局设置（SyncableSettingsDto，如作品的字体偏好）进行强类型校验的加载（load_local_settings）与安全性持久化落盘（save_local_settings）。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/mod.rs 引用，用于实例化设置后端并绑定为 QML 全局上下文属性。
// =============================================================================

use core::pin::Pin;
use cxx_qt::CxxQtType;

use super::*;
use crate::backend::AppRef;
use crate::backend::DomainSnapshot;

fn setting_upserts(group: &str, json: &str) -> Vec<writer_core::search::SearchIndexUpdate> {
    writer_core::search::extractor::extract_settings_from_json(group, json)
        .into_iter()
        .map(|entry| writer_core::search::SearchIndexUpdate {
            action: writer_core::search::SearchIndexAction::Upsert,
            object_id: entry.object_id,
            scope: entry.scope,
            title: entry.title,
            body: entry.body,
            target: Some(entry.target),
        })
        .collect()
}
use crate::platform::linux_qt::desktop_settings;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "settings_backend_new"]
        fn make_unique() -> UniquePtr<SettingsBackend>;
    }

    extern "RustQt" {
        // Issue #1072 评论 B5：属性全部自定义 READ/WRITE（实时读/写 AppBackend 设置），
        // 通知信号沿用迁移前的名字，QML 的 onSettings_changed 等不用改。
        #[qobject]
        #[qproperty(f32, setting_font_size, READ = setting_font_size, WRITE = set_setting_font_size, NOTIFY = settings_changed)]
        #[qproperty(f32, setting_line_spacing, READ = setting_line_spacing, WRITE = set_setting_line_spacing, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_auto_save_enabled, READ = setting_auto_save_enabled, WRITE = set_setting_auto_save_enabled, NOTIFY = settings_changed)]
        #[qproperty(u32, setting_auto_save_delay_ms, READ = setting_auto_save_delay_ms, WRITE = set_setting_auto_save_delay_ms, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_auto_indent_enabled, READ = setting_auto_indent_enabled, WRITE = set_setting_auto_indent_enabled, NOTIFY = settings_changed)]
        #[qproperty(f32, setting_auto_indent_width, READ = setting_auto_indent_width, WRITE = set_setting_auto_indent_width, NOTIFY = settings_changed)]
        #[qproperty(QString, setting_appearance_mode, READ = setting_appearance_mode, WRITE = set_setting_appearance_mode, NOTIFY = settings_changed)]
        #[qproperty(QString, setting_selected_builtin_theme_id, READ = setting_selected_builtin_theme_id, WRITE = set_setting_selected_builtin_theme_id, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_typing_animation_enabled, READ = setting_typing_animation_enabled, WRITE = set_setting_typing_animation_enabled, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_smooth_cursor_enabled, READ = setting_smooth_cursor_enabled, WRITE = set_setting_smooth_cursor_enabled, NOTIFY = settings_changed)]
        #[qproperty(u32, setting_typing_animation_duration_ms, READ = setting_typing_animation_duration_ms, WRITE = set_setting_typing_animation_duration_ms, NOTIFY = settings_changed)]
        #[qproperty(u32, setting_smooth_cursor_duration_ms, READ = setting_smooth_cursor_duration_ms, WRITE = set_setting_smooth_cursor_duration_ms, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_coordinated_text_cursor_animation_enabled, READ = setting_coordinated_text_cursor_animation_enabled, WRITE = set_setting_coordinated_text_cursor_animation_enabled, NOTIFY = settings_changed)]
        #[qproperty(bool, ai_available, READ = ai_available, NOTIFY = ai_available_changed)]
        #[qproperty(bool, ai_enabled, READ = ai_enabled, WRITE = set_ai_enabled, NOTIFY = ai_enabled_changed)]
        #[qproperty(f64, setting_desktop_sidebar_width, READ = setting_desktop_sidebar_width, WRITE = set_setting_desktop_sidebar_width, NOTIFY = settings_changed)]
        #[qproperty(f64, setting_desktop_tool_pane_width, READ = setting_desktop_tool_pane_width, WRITE = set_setting_desktop_tool_pane_width, NOTIFY = settings_changed)]
        #[qproperty(f64, setting_desktop_editor_width, READ = setting_desktop_editor_width, WRITE = set_setting_desktop_editor_width, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_diagnostics_enabled, READ = setting_diagnostics_enabled, WRITE = set_setting_diagnostics_enabled, NOTIFY = settings_changed)]
        #[qproperty(bool, setting_diagnostics_verbose, READ = setting_diagnostics_verbose, WRITE = set_setting_diagnostics_verbose, NOTIFY = settings_changed)]
        type SettingsBackend = super::SettingsBackendRust;

        fn setting_font_size(self: &SettingsBackend) -> f32;

        fn setting_line_spacing(self: &SettingsBackend) -> f32;

        fn setting_auto_save_enabled(self: &SettingsBackend) -> bool;

        fn setting_auto_save_delay_ms(self: &SettingsBackend) -> u32;

        fn setting_auto_indent_enabled(self: &SettingsBackend) -> bool;

        fn setting_auto_indent_width(self: &SettingsBackend) -> f32;

        fn setting_appearance_mode(self: &SettingsBackend) -> QString;

        fn setting_selected_builtin_theme_id(self: &SettingsBackend) -> QString;

        fn setting_typing_animation_enabled(self: &SettingsBackend) -> bool;

        fn setting_smooth_cursor_enabled(self: &SettingsBackend) -> bool;

        fn setting_typing_animation_duration_ms(self: &SettingsBackend) -> u32;

        fn setting_smooth_cursor_duration_ms(self: &SettingsBackend) -> u32;

        fn setting_coordinated_text_cursor_animation_enabled(self: &SettingsBackend) -> bool;

        fn ai_available(self: &SettingsBackend) -> bool;

        fn ai_enabled(self: &SettingsBackend) -> bool;

        fn setting_desktop_sidebar_width(self: &SettingsBackend) -> f64;

        fn setting_desktop_tool_pane_width(self: &SettingsBackend) -> f64;

        fn setting_desktop_editor_width(self: &SettingsBackend) -> f64;

        fn setting_diagnostics_enabled(self: &SettingsBackend) -> bool;

        fn setting_diagnostics_verbose(self: &SettingsBackend) -> bool;

        fn set_setting_font_size(self: Pin<&mut SettingsBackend>, value: f32);

        fn set_setting_line_spacing(self: Pin<&mut SettingsBackend>, value: f32);

        fn set_setting_auto_save_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_auto_save_delay_ms(self: Pin<&mut SettingsBackend>, value: u32);

        fn set_setting_auto_indent_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_auto_indent_width(self: Pin<&mut SettingsBackend>, value: f32);

        fn set_setting_appearance_mode(self: Pin<&mut SettingsBackend>, value: QString);

        fn set_setting_selected_builtin_theme_id(self: Pin<&mut SettingsBackend>, value: QString);

        fn set_setting_typing_animation_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_smooth_cursor_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_typing_animation_duration_ms(self: Pin<&mut SettingsBackend>, value: u32);

        fn set_setting_smooth_cursor_duration_ms(self: Pin<&mut SettingsBackend>, value: u32);

        fn set_setting_coordinated_text_cursor_animation_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_ai_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_desktop_sidebar_width(self: Pin<&mut SettingsBackend>, value: f64);

        fn set_setting_desktop_tool_pane_width(self: Pin<&mut SettingsBackend>, value: f64);

        fn set_setting_desktop_editor_width(self: Pin<&mut SettingsBackend>, value: f64);

        fn set_setting_diagnostics_enabled(self: Pin<&mut SettingsBackend>, value: bool);

        fn set_setting_diagnostics_verbose(self: Pin<&mut SettingsBackend>, value: bool);

        #[qsignal]
        fn settings_changed(self: Pin<&mut SettingsBackend>);

        #[qsignal]
        fn theme_data_changed(self: Pin<&mut SettingsBackend>);

        #[qsignal]
        fn save_requested(self: Pin<&mut SettingsBackend>);

        #[qsignal]
        fn ai_enabled_changed(self: Pin<&mut SettingsBackend>);

        #[qsignal]
        fn ai_available_changed(self: Pin<&mut SettingsBackend>);

        #[qinvokable]
        fn load_local_settings(self: Pin<&mut SettingsBackend>);

        #[qinvokable]
        fn save_local_settings(self: Pin<&mut SettingsBackend>) -> bool;

        #[qinvokable]
        fn debounced_save_local_settings(self: Pin<&mut SettingsBackend>);

        #[qinvokable]
        fn do_save_local_settings(self: Pin<&mut SettingsBackend>) -> bool;

        #[qinvokable]
        fn flush_pending_settings_save(self: Pin<&mut SettingsBackend>) -> bool;

        #[qinvokable]
        fn desktop_layout_json(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn set_desktop_pane_width(self: Pin<&mut SettingsBackend>, page_key: QString, side: QString, value: f64);

        #[qinvokable]
        fn set_desktop_pane_collapsed(self: Pin<&mut SettingsBackend>, page_key: QString, part: QString, collapsed: bool);

        #[qinvokable]
        fn export_diagnostics_pack(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn clear_logs(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn copy_device_info(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn open_log_directory(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn copy_text_to_clipboard(self: Pin<&mut SettingsBackend>, text: QString) -> QString;

        #[qinvokable]
        fn list_builtin_themes_json(self: &SettingsBackend) -> QString;

        #[qinvokable]
        fn refresh_theme_data(self: Pin<&mut SettingsBackend>);

    }
}

/// QML 可见的设置后端在 Rust 侧的状态（Issue #1072：CXX-Qt 迁移）。
///
/// 业务读写仍在本结构体上（实时读写 AppBackend 设置）；QObject 包装层负责
/// Pin 上的调用与信号发送。业务方法拿不到 Pin，通知先记在 pending 上。
#[derive(Default)]
pub struct SettingsBackendRust {
    pending_save: bool,
    app: AppRef,
    settings_changed_pending: std::cell::Cell<bool>,
    theme_data_changed_pending: std::cell::Cell<bool>,
    save_requested_pending: std::cell::Cell<bool>,
    ai_enabled_changed_pending: std::cell::Cell<bool>,
    ai_available_changed_pending: std::cell::Cell<bool>,
}

impl SettingsBackendRust {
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

    fn setting_font_size(&self) -> f32 {
        self.snap().setting_font_size
    }
    fn set_setting_font_size(&mut self, val: f32) {
        if self
            .with_app_mut(|app| app.set_setting_font_size(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_line_spacing(&self) -> f32 {
        self.snap().setting_line_spacing
    }
    fn set_setting_line_spacing(&mut self, val: f32) {
        if self
            .with_app_mut(|app| app.set_setting_line_spacing(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_auto_save_enabled(&self) -> bool {
        self.snap().setting_auto_save_enabled
    }
    fn set_setting_auto_save_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_auto_save_enabled(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_auto_save_delay_ms(&self) -> u32 {
        self.snap().setting_auto_save_delay_ms
    }
    fn set_setting_auto_save_delay_ms(&mut self, val: u32) {
        if self
            .with_app_mut(|app| app.set_setting_auto_save_delay_ms(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_auto_indent_enabled(&self) -> bool {
        self.snap().setting_auto_indent_enabled
    }
    fn set_setting_auto_indent_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_auto_indent_enabled(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_auto_indent_width(&self) -> f32 {
        self.snap().setting_auto_indent_width
    }
    fn set_setting_auto_indent_width(&mut self, val: f32) {
        if self
            .with_app_mut(|app| app.set_setting_auto_indent_width(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    // Issue #705: SettingsBackend::setting_theme_mode 已删除。
    // 运行时主题状态只通过 LinuxThemeController.theme_state_json 发布。
    fn setting_appearance_mode(&self) -> QString {
        self.with_app(|app| app.setting_appearance_mode())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn set_setting_appearance_mode(&mut self, val: QString) {
        if self
            .with_app_mut(|app| app.set_setting_appearance_mode(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_selected_builtin_theme_id(&self) -> QString {
        self.with_app(|app| app.setting_selected_builtin_theme_id())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn set_setting_selected_builtin_theme_id(&mut self, val: QString) {
        if self
            .with_app_mut(|app| app.set_setting_selected_builtin_theme_id(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    // Issue #701 评论 5699565102: resolved_theme_palette_json /
    // resolved_builtin_themes_json / resolved_palette_records_json /
    // resolved_appearance_mode / resolved_color_source 已删除。
    // 运行时主题解析统一由 LinuxThemeController 负责。
    fn setting_typing_animation_enabled(&self) -> bool {
        self.snap().setting_typing_animation_enabled
    }
    fn set_setting_typing_animation_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_typing_animation_enabled(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_smooth_cursor_enabled(&self) -> bool {
        self.snap().setting_smooth_cursor_enabled
    }
    fn set_setting_smooth_cursor_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_smooth_cursor_enabled(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_typing_animation_duration_ms(&self) -> u32 {
        self.snap().setting_typing_animation_duration_ms
    }
    fn set_setting_typing_animation_duration_ms(&mut self, val: u32) {
        if self
            .with_app_mut(|app| app.set_setting_typing_animation_duration_ms(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_smooth_cursor_duration_ms(&self) -> u32 {
        self.snap().setting_smooth_cursor_duration_ms
    }
    fn set_setting_smooth_cursor_duration_ms(&mut self, val: u32) {
        if self
            .with_app_mut(|app| app.set_setting_smooth_cursor_duration_ms(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    // Issue #756: 协同动画显式模式开关 getter/setter。
    fn setting_coordinated_text_cursor_animation_enabled(&self) -> bool {
        self.snap()
            .setting_coordinated_text_cursor_animation_enabled
    }
    fn set_setting_coordinated_text_cursor_animation_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_coordinated_text_cursor_animation_enabled(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn ai_available(&self) -> bool {
        self.snap().ai_available
    }
    fn ai_enabled(&self) -> bool {
        self.snap().ai_enabled
    }
    fn set_ai_enabled(&mut self, val: bool) {
        if self.with_app_mut(|app| app.set_ai_enabled(val)).is_ok() {
            self.ai_enabled_changed_pending.set(true);
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_desktop_sidebar_width(&self) -> f64 {
        self.snap().setting_desktop_sidebar_width
    }
    fn set_setting_desktop_sidebar_width(&mut self, val: f64) {
        if self
            .with_app_mut(|app| app.set_setting_desktop_sidebar_width(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_desktop_tool_pane_width(&self) -> f64 {
        self.snap().setting_desktop_tool_pane_width
    }
    fn set_setting_desktop_tool_pane_width(&mut self, val: f64) {
        if self
            .with_app_mut(|app| app.set_setting_desktop_tool_pane_width(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_desktop_editor_width(&self) -> f64 {
        self.snap().setting_desktop_editor_width
    }
    fn set_setting_desktop_editor_width(&mut self, val: f64) {
        if self
            .with_app_mut(|app| app.set_setting_desktop_editor_width(val))
            .is_ok()
        {
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_diagnostics_enabled(&self) -> bool {
        self.snap().setting_diagnostics_enabled
    }
    fn set_setting_diagnostics_enabled(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_diagnostics_enabled(val))
            .is_ok()
        {
            // 配置事实来源是 Core LocalSettings；此处只同步到共享 Rust 诊断后端。
            let verbose = self.setting_diagnostics_verbose();
            writer_diagnostics::set_config(val, verbose);
            self.settings_changed_pending.set(true);
        }
    }
    fn setting_diagnostics_verbose(&self) -> bool {
        self.snap().setting_diagnostics_verbose
    }
    fn set_setting_diagnostics_verbose(&mut self, val: bool) {
        if self
            .with_app_mut(|app| app.set_setting_diagnostics_verbose(val))
            .is_ok()
        {
            // 配置事实来源是 Core LocalSettings；此处只同步到共享 Rust 诊断后端。
            let enabled = self.setting_diagnostics_enabled();
            writer_diagnostics::set_config(enabled, val);
            self.settings_changed_pending.set(true);
        }
    }
    fn load_local_settings(&mut self) {
        if self.with_app_mut(|app| app.load_local_settings()).is_err() {
            crate::backend::app_backend::debug_error_static(
                "settings_backend",
                "BORROW_CONFLICT",
                "load_local_settings skipped due to borrow conflict",
            );
        }
        // 配置事实来源是 Core LocalSettings；同步到共享 Rust 诊断后端。
        let enabled = self.setting_diagnostics_enabled();
        let verbose = self.setting_diagnostics_verbose();
        writer_diagnostics::set_config(enabled, verbose);
        self.settings_changed_pending.set(true);
        self.theme_data_changed_pending.set(true);
    }
    fn save_local_settings(&mut self) -> bool {
        let saved = match self.with_app_mut(|app| app.save_local_settings()) {
            Ok(result) => result,
            Err(_) => {
                crate::backend::app_backend::debug_error_static(
                    "settings_backend",
                    "BORROW_CONFLICT",
                    "save_local_settings skipped due to borrow conflict",
                );
                false
            }
        };
        // Issue #1069：只有确认保存成功才清除待保存标记；失败保留 true，
        // 让下一次 flush_pending_settings_save / do_save_local_settings 真正重试。
        if saved {
            self.pending_save = false;
        }
        saved
    }

    /// 标记设置已变更，需要延迟保存。
    /// QML 层用 Timer 监听 save_requested 信号，延迟 300ms 后调用 do_save_local_settings()。
    fn debounced_save_local_settings(&mut self) {
        self.pending_save = true;
        self.save_requested_pending.set(true);
    }

    /// 实际执行保存（由 QML Timer 触发）
    fn do_save_local_settings(&mut self) -> bool {
        if !self.pending_save {
            return true; // 没有待保存的设置
        }
        self.save_local_settings()
    }

    /// 应用关闭前 flush pending save
    fn flush_pending_settings_save(&mut self) -> bool {
        if self.pending_save {
            self.save_local_settings()
        } else {
            true
        }
    }

    /// Issue #1014：页面级栏宽 / 折叠状态以 `DesktopSettings` 为唯一事实来源。
    fn desktop_layout_json(&self) -> QString {
        self.with_app(|app| {
            serde_json::to_string(&app.current_desktop_layout).unwrap_or_else(|_| "{}".to_string())
        })
        .map(Into::into)
        .unwrap_or_else(|_| "{}".into())
    }

    fn set_desktop_pane_width(&mut self, page_key: QString, side: QString, value: f64) {
        let page_key = page_key.to_string();
        let side = side.to_string();
        let ok = self
            .with_app_mut(|app| {
                let entry = app
                    .current_desktop_layout
                    .page_pane_overrides
                    .entry(page_key.clone())
                    .or_default();
                if side == "left" {
                    entry.left = Some(value);
                } else {
                    entry.right = Some(value);
                }
                // 旧字段只作为兼容镜像，右栏旧语义不含 56vp 工具轨。
                if page_key == "writing" {
                    if side == "left" {
                        app.current_setting_desktop_sidebar_width = value;
                        app.current_desktop_layout.desktop_sidebar_width = value;
                    } else {
                        let drawer = (value - 56.0).max(0.0);
                        app.current_setting_desktop_tool_pane_width = drawer;
                        app.current_desktop_layout.desktop_tool_pane_width = drawer;
                    }
                }
            })
            .is_ok();
        if ok {
            self.debounced_save_local_settings();
        }
    }

    fn set_desktop_pane_collapsed(&mut self, page_key: QString, part: QString, collapsed: bool) {
        let page_key = page_key.to_string();
        let part = part.to_string();
        let ok = self
            .with_app_mut(|app| {
                let entry = app
                    .current_desktop_layout
                    .page_collapsed
                    .entry(page_key)
                    .or_default();
                match part.as_str() {
                    "left" => entry.left = collapsed,
                    "right" => entry.right = collapsed,
                    "topBar" => entry.top_bar = collapsed,
                    _ => {}
                }
            })
            .is_ok();
        if ok {
            self.debounced_save_local_settings();
        }
    }

    fn export_diagnostics_pack(&self) -> QString {
        self.with_app(|app| {
            let app_data_root = std::path::PathBuf::from(&app.current_data_root);

            // 确定导出目录：优先 workspace/app-meta/diagnostics，不可写则回退到平台标准目录。
            let export_dir = determine_export_dir(&app_data_root);
            if let Err(e) = std::fs::create_dir_all(&export_dir) {
                eprintln!(
                    "[SettingsBackend] export_diagnostics_pack: create export dir failed: {}",
                    e
                );
                let envelope = serde_json::json!({
                    "success": false,
                    "error": format!("create export dir failed: {e}")
                });
                return envelope.to_string().into();
            }

            // 清理上一次导出的 zip 包（保留目录）。
            if let Ok(entries) = std::fs::read_dir(&export_dir) {
                for entry in entries.filter_map(|e| e.ok()) {
                    let path = entry.path();
                    if path.extension().is_some_and(|ext| ext == "zip") {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }

            // 构造平台附件：runtime_info.json、system_info.json、device_info.json、
            // app_settings_sanitized.json、sync_operation_state.json、full_sync_state.json、
            // sync_conflicts.json、sync_runtime.json。附件内容由平台采集器提供，脱敏和打包由
            // writer_diagnostics::export 接管。
            let attachments = build_export_attachments(app, &app_data_root);

            // 调用共享 Rust exporter 生成 zip 包。
            match writer_diagnostics::export(&export_dir, &attachments) {
                Ok(path) => {
                    let path_str = path.to_string_lossy().to_string();
                    let export_dir_str = export_dir.to_string_lossy().to_string();
                    // Construct file:// URL for QML consumption.
                    // Normalize path separators for QML file:// URL consumption.
                    let dir_url_path = export_dir_str.replace('\\', "/");
                    let export_dir_url = if dir_url_path.starts_with('/') {
                        format!("file://{}", dir_url_path)
                    } else {
                        format!("file:///{}", dir_url_path)
                    };
                    let open_result = if !export_dir.as_os_str().is_empty() {
                        crate::platform_utils::open_directory(&export_dir_str)
                    } else {
                        Err("导出目录为空".to_string())
                    };
                    let envelope = serde_json::json!({
                        "success": true,
                        "path": path_str,
                        "nativePath": path_str,
                        "zipPath": path_str,
                        "nativeZipPath": path_str,
                        "exportDir": export_dir_str,
                        "nativeExportDir": export_dir_str,
                        "exportDirUrl": export_dir_url,
                        "openedExportDir": open_result.is_ok(),
                        "openExportDirError": open_result.err()
                    });
                    envelope.to_string().into()
                }
                Err(e) => {
                    eprintln!("[SettingsBackend] export_diagnostics_pack failed: {}", e);
                    let envelope = serde_json::json!({
                        "success": false,
                        "error": e
                    });
                    envelope.to_string().into()
                }
            }
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }

    fn clear_logs(&self) -> QString {
        // 调用共享 Rust 诊断后端清空日志文件。
        if writer_diagnostics::clear() {
            "ok".into()
        } else {
            eprintln!(
                "[SettingsBackend] clear_logs failed: writer_diagnostics::clear returned false"
            );
            QString::from("clear failed: writer timeout or error")
        }
    }

    fn copy_device_info(&self) -> QString {
        // 构造设备信息 JSON（平台采集器，不脱敏；脱敏由 Rust 后端在导出时接管）。
        device_info_json().into()
    }

    fn open_log_directory(&self) -> QString {
        // Issue #803: 打开诊断根目录 ~/.sujianxiezuo/diagnostics/，这样用户能看到
        // startup/runtime/crash/exports 全部子目录，而不是只看到 runtime 子目录。
        let diag_dir = writer_platform_linux::diagnostics_dir();
        if let Err(e) = std::fs::create_dir_all(&diag_dir) {
            eprintln!(
                "[SettingsBackend] open_log_directory: create diag dir failed: {}",
                e
            );
        }
        match crate::platform_utils::open_directory(&diag_dir.to_string_lossy()) {
            Ok(()) => "ok".into(),
            Err(e) => {
                eprintln!("[SettingsBackend] open_log_directory failed: {}", e);
                e.into()
            }
        }
    }

    fn copy_text_to_clipboard(&mut self, text: QString) -> QString {
        self.with_app(|app| app.copy_text_to_clipboard_json(&text.to_string()))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json())
            .into()
    }

    fn list_builtin_themes_json(&self) -> QString {
        self.with_app(|app| {
            if let Some(core) = app.core_api() {
                let themes = core.list_builtin_themes();
                QString::from(serde_json::to_string(&themes).unwrap_or_else(|_| "[]".to_string()))
            } else {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            }
        })
        .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }

    fn refresh_theme_data(&mut self) {
        self.theme_data_changed_pending.set(true);
    }
}

impl AppBackend {
    // Included inside impl AppBackend from app_backend.rs.
    // Deprecated compatibility methods for this Linux backend domain.

    // AppBackend::set_setting_font_size
    // NOTE: No longer calls save_local_settings() immediately.
    // Saving is debounced at the QML layer (debouncedSave/flushSave).
    pub(crate) fn set_setting_font_size(&mut self, val: f32) {
        self.current_setting_font_size = val;
    }

    // AppBackend::set_setting_line_spacing
    pub(crate) fn set_setting_line_spacing(&mut self, val: f32) {
        self.current_setting_line_spacing = val;
    }

    // AppBackend::set_setting_auto_save_enabled
    pub(crate) fn set_setting_auto_save_enabled(&mut self, val: bool) {
        self.current_setting_auto_save_enabled = val;
    }

    // AppBackend::set_setting_auto_save_delay_ms
    pub(crate) fn set_setting_auto_save_delay_ms(&mut self, val: u32) {
        self.current_setting_auto_save_delay_ms = val;
    }

    // AppBackend::set_setting_auto_indent_enabled
    pub(crate) fn set_setting_auto_indent_enabled(&mut self, val: bool) {
        self.current_setting_auto_indent_enabled = val;
    }

    // AppBackend::set_setting_auto_indent_width
    pub(crate) fn set_setting_auto_indent_width(&mut self, val: f32) {
        self.current_setting_auto_indent_width = val;
    }

    // Issue #705: AppBackend::setting_theme_mode 已删除。运行时只认
    // current_setting_appearance_mode。app_state_json 的 themeMode 字段
    // 改读 current_setting_appearance_mode(诊断日志用)。

    pub(crate) fn setting_appearance_mode(&self) -> QString {
        self.current_setting_appearance_mode.clone().into()
    }

    pub(crate) fn set_setting_appearance_mode(&mut self, val: QString) {
        // Issue #705 评论 5716919024: 运行时只允许 system/light/dark,
        // 非法值归一成 system,避免 LinuxThemeController 把未知值默默当 system。
        let s = val.to_string();
        self.current_setting_appearance_mode = match s.as_str() {
            "system" | "light" | "dark" => s,
            _ => "system".to_string(),
        };
    }

    pub(crate) fn setting_selected_builtin_theme_id(&self) -> QString {
        self.current_setting_selected_builtin_theme_id
            .clone()
            .into()
    }

    pub(crate) fn set_setting_selected_builtin_theme_id(&mut self, val: QString) {
        self.current_setting_selected_builtin_theme_id = val.to_string();
    }

    // AppBackend::set_setting_typing_animation_enabled
    pub(crate) fn set_setting_typing_animation_enabled(&mut self, val: bool) {
        self.current_setting_typing_animation_enabled = val;
    }

    // AppBackend::set_setting_smooth_cursor_enabled
    pub(crate) fn set_setting_smooth_cursor_enabled(&mut self, val: bool) {
        self.current_setting_smooth_cursor_enabled = val;
    }

    // AppBackend::set_setting_typing_animation_duration_ms
    pub(crate) fn set_setting_typing_animation_duration_ms(&mut self, val: u32) {
        self.current_setting_typing_animation_duration_ms = val;
    }

    // AppBackend::set_setting_smooth_cursor_duration_ms
    pub(crate) fn set_setting_smooth_cursor_duration_ms(&mut self, val: u32) {
        self.current_setting_smooth_cursor_duration_ms = val;
    }

    // Issue #756: AppBackend::set_setting_coordinated_text_cursor_animation_enabled
    pub(crate) fn set_setting_coordinated_text_cursor_animation_enabled(&mut self, val: bool) {
        self.current_setting_coordinated_text_cursor_animation_enabled = val;
    }

    // AppBackend::set_setting_diagnostics_enabled
    pub(crate) fn set_setting_diagnostics_enabled(&mut self, val: bool) {
        self.current_setting_diagnostics_enabled = val;
    }

    // AppBackend::set_setting_diagnostics_verbose
    pub(crate) fn set_setting_diagnostics_verbose(&mut self, val: bool) {
        self.current_setting_diagnostics_verbose = val;
    }

    // AppBackend::set_setting_desktop_sidebar_width
    pub(crate) fn set_setting_desktop_sidebar_width(&mut self, val: f64) {
        self.current_setting_desktop_sidebar_width = val;
    }

    // AppBackend::set_setting_desktop_tool_pane_width
    pub(crate) fn set_setting_desktop_tool_pane_width(&mut self, val: f64) {
        self.current_setting_desktop_tool_pane_width = val;
    }

    // AppBackend::set_setting_desktop_editor_width
    pub(crate) fn set_setting_desktop_editor_width(&mut self, val: f64) {
        self.current_setting_desktop_editor_width = val;
    }

    // AppBackend::load_app_theme_mode
    pub(crate) fn load_app_theme_mode(&mut self) {
        // Load theme mode from app_config (when no workspace is open)
        // Default to "system"
        // Issue #705: current_setting_theme_mode 已删除,只认 appearance_mode。
        // Issue #1005: Android 设备配色不进入 Qt 运行时状态。
        self.current_setting_appearance_mode = "system".to_string();
    }

    /// 平台桌面设置迁移用的数据根目录：已打开工作区时取 `current_data_root`；
    /// 否则为空路径（此时只读平台新文件，不做旧设置迁移）。
    fn desktop_settings_data_root(&self) -> std::path::PathBuf {
        if self.current_has_data_root && !self.current_data_root.is_empty() {
            std::path::PathBuf::from(&self.current_data_root)
        } else {
            std::path::PathBuf::new()
        }
    }

    // AppBackend::load_local_settings
    pub(crate) fn load_local_settings(&mut self) {
        self.debug_log("settings", "load_local_settings_start", "");
        // Issue #920：窗口几何 / 侧栏 / 编辑器宽度是 Qt 平台本地状态，
        // 从平台层加载，不再存在于 Core LocalSettings。
        // 旧 Core `settings.local.json` 在用户数据根目录（不一定等于 XDG 配置目录），
        // 迁移必须传入真实数据根，否则自定义数据目录的用户会掉到默认栏宽。
        let desktop = desktop_settings::load(&self.desktop_settings_data_root());
        self.current_desktop_layout = desktop.clone();
        self.current_setting_desktop_sidebar_width = desktop.desktop_sidebar_width;
        self.current_setting_desktop_tool_pane_width = desktop.desktop_tool_pane_width;
        self.current_setting_desktop_editor_width = desktop.desktop_editor_width;
        if let Some(core) = self.core_api() {
            let local_load = core.load_local_settings();
            self.debug_log(
                "settings",
                "load_local_settings_result",
                &format!("success={}", local_load.is_ok()),
            );
            if let Ok(settings) = local_load {
                self.current_setting_line_spacing = settings.editor_line_spacing_multiplier;
                self.current_setting_auto_save_enabled = settings.auto_save_enabled;
                self.current_setting_auto_save_delay_ms = settings.auto_save_delay_ms as u32;
                self.current_setting_auto_indent_enabled = settings.auto_indent_enabled;
                self.current_setting_auto_indent_width = settings.auto_indent_width;
                self.current_setting_typing_animation_enabled =
                    settings.editor_typing_animation_enabled;
                self.current_setting_smooth_cursor_enabled = settings.editor_smooth_cursor_enabled;
                self.current_setting_typing_animation_duration_ms =
                    settings.editor_typing_animation_duration_ms as u32;
                self.current_setting_smooth_cursor_duration_ms =
                    settings.editor_smooth_cursor_duration_ms as u32;
                // Issue #756: 从 Core 读入协同动画显式模式开关。
                self.current_setting_coordinated_text_cursor_animation_enabled =
                    settings.editor_coordinated_text_cursor_animation_enabled;
                self.current_ai_enabled = settings.ai_enabled;
                self.current_setting_diagnostics_enabled = settings.diagnostics_enabled;
                self.current_setting_diagnostics_verbose = settings.diagnostics_verbose;
            }

            let syncable_load = core.load_syncable_settings();
            self.debug_log(
                "settings",
                "load_syncable_settings_result",
                &format!("success={}", syncable_load.is_ok()),
            );
            if let Ok(sync_settings) = syncable_load {
                self.current_setting_font_size = sync_settings.font_size as f32;
                if self.current_setting_font_size <= 0.0 {
                    if let Ok(local) = core.load_local_settings() {
                        self.current_setting_font_size = local.editor_font_size;
                    }
                    if self.current_setting_font_size <= 0.0 {
                        self.current_setting_font_size = 16.0;
                    }
                }
                if let Ok(local) = core.load_local_settings() {
                    // Issue #705: current_setting_theme_mode 已删除。
                    // 运行时只认 current_setting_appearance_mode。
                    // Issue #1005: 不再读取 color_source/saved_palette；Android
                    // 设备配色不会进入 Qt 主题解析。
                    self.current_setting_appearance_mode = local.appearance_mode.clone();
                    if self.current_setting_appearance_mode.is_empty() {
                        self.current_setting_appearance_mode = "system".to_string();
                    }
                    self.current_setting_selected_builtin_theme_id =
                        local.selected_builtin_theme_id.clone();
                }
            } else {
                self.current_setting_appearance_mode = "system".to_string();
                self.current_setting_selected_builtin_theme_id = String::new();
                if let Ok(local) = core.load_local_settings() {
                    self.current_setting_font_size = local.editor_font_size;
                }
                if self.current_setting_font_size <= 0.0 {
                    self.current_setting_font_size = 16.0;
                }
                // Issue #705: current_setting_theme_mode 已删除。
            }

            self.debug_log(
                "settings",
                "load_local_settings_success",
                &format!(
                    "fontSize={}, appearanceMode={}",
                    self.current_setting_font_size, self.current_setting_appearance_mode
                ),
            );
        } else {
            self.debug_warn(
                "settings",
                "load_local_settings_failed",
                "core_not_initialized",
            );
        }
    }

    // AppBackend::save_local_settings
    pub(crate) fn save_local_settings(&mut self) -> bool {
        self.debug_log("settings", "save_local_settings_start", "");
        let mut error_msg: Option<String> = None;
        let mut settings_updates: Vec<writer_core::search::SearchIndexUpdate> = Vec::new();
        // Issue #920：窗口 / 栏宽是 Qt 平台本地状态，写入平台层 JSON，
        // 不再写 Core LocalSettings（Core 已删除这些字段）。
        let sidebar_width = self.current_setting_desktop_sidebar_width;
        let tool_pane_width = self.current_setting_desktop_tool_pane_width;
        let editor_width = self.current_setting_desktop_editor_width;
        let mut desktop_layout = self.current_desktop_layout.clone();
        desktop_layout.desktop_sidebar_width = sidebar_width;
        desktop_layout.desktop_tool_pane_width = tool_pane_width;
        desktop_layout.desktop_editor_width = editor_width;
        if let Err(e) = desktop_settings::update(&self.desktop_settings_data_root(), |settings| {
            *settings = desktop_layout.clone();
        }) {
            error_msg = Some(format!("desktop settings save failed: {e}"));
        }
        if let Some(core) = self.core_api() {
            let mut local = core.load_local_settings().unwrap_or_else(|_| {
                writer_core::api::types::LocalSettingsDto::from(
                    writer_core::settings::LocalSettings::default(),
                )
            });
            local.editor_font_size = self.current_setting_font_size;
            local.editor_line_spacing_multiplier = self.current_setting_line_spacing;
            local.auto_save_enabled = self.current_setting_auto_save_enabled;
            local.auto_save_delay_ms = u64::from(self.current_setting_auto_save_delay_ms);
            local.auto_indent_enabled = self.current_setting_auto_indent_enabled;
            local.auto_indent_width = self.current_setting_auto_indent_width;
            local.editor_typing_animation_enabled = self.current_setting_typing_animation_enabled;
            local.editor_smooth_cursor_enabled = self.current_setting_smooth_cursor_enabled;
            local.editor_typing_animation_duration_ms =
                u64::from(self.current_setting_typing_animation_duration_ms);
            local.editor_smooth_cursor_duration_ms =
                u64::from(self.current_setting_smooth_cursor_duration_ms);
            // Issue #756: 把协同动画显式模式开关写回 Core。
            local.editor_coordinated_text_cursor_animation_enabled =
                self.current_setting_coordinated_text_cursor_animation_enabled;
            local.ai_enabled = self.current_ai_enabled;
            local.diagnostics_enabled = self.current_setting_diagnostics_enabled;
            local.diagnostics_verbose = self.current_setting_diagnostics_verbose;
            // Issue #1005: 保留 color_source/dynamic_color_enabled/selected_palette_id
            // 的既有值，Qt 不再读写设备配色字段。
            local.appearance_mode = self.current_setting_appearance_mode.clone();
            local.selected_builtin_theme_id =
                self.current_setting_selected_builtin_theme_id.clone();

            let local_result = core.save_local_settings(local.clone());
            let local_envelope = match local_result {
                Ok(data) => writer_core::api::ResultEnvelope::success_with_changes(
                    data,
                    vec!["settings.local.json".to_string()],
                    vec![writer_core::api::ChangedEntityDto {
                        entity_type: "SettingsSaved".to_string(),
                        entity_id: None,
                    }],
                ),
                Err(error) => writer_core::api::ResultEnvelope::<bool>::error(error),
            };
            self.debug_log(
                "settings",
                "save_local_settings_result",
                &format!("success={}", local_envelope.success),
            );
            if !local_envelope.success {
                let error_code = local_envelope.error_code.as_deref().unwrap_or("UNKNOWN");
                let message_key = local_envelope.message_key.as_deref().unwrap_or("");
                let resolved_key = if !message_key.is_empty() {
                    crate::backend::message_key_mapper::resolve_message_key(message_key).to_string()
                } else {
                    "error.other".to_string()
                };
                error_msg = Some(format!("{} ({})", resolved_key, error_code));
            } else {
                settings_updates.extend(setting_upserts(
                    "local",
                    &serde_json::to_string(&local).unwrap_or_default(),
                ));
            }

            let mut syncable = core.load_syncable_settings().unwrap_or_else(|_| {
                writer_core::api::types::SyncableSettingsDto::from(
                    writer_core::settings::SyncableSettings::default(),
                )
            });
            syncable.font_size = f64::from(self.current_setting_font_size);

            let syncable_result = core.save_syncable_settings(syncable.clone());
            let syncable_envelope = match syncable_result {
                Ok(data) => writer_core::api::ResultEnvelope::success_with_changes(
                    data,
                    vec!["settings.sync.json".to_string()],
                    vec![writer_core::api::ChangedEntityDto {
                        entity_type: "SettingsSaved".to_string(),
                        entity_id: None,
                    }],
                ),
                Err(error) => writer_core::api::ResultEnvelope::<bool>::error(error),
            };
            self.debug_log(
                "settings",
                "save_syncable_settings_result",
                &format!("success={}", syncable_envelope.success),
            );
            if !syncable_envelope.success {
                let error_code = syncable_envelope.error_code.as_deref().unwrap_or("UNKNOWN");
                let message_key = syncable_envelope.message_key.as_deref().unwrap_or("");
                let resolved_key = if !message_key.is_empty() {
                    crate::backend::message_key_mapper::resolve_message_key(message_key).to_string()
                } else {
                    "error.other".to_string()
                };
                error_msg = Some(format!("{} ({})", resolved_key, error_code));
            } else {
                settings_updates.extend(setting_upserts(
                    "sync",
                    &serde_json::to_string(&syncable).unwrap_or_default(),
                ));
            }
        } else {
            error_msg = Some("Core 未初始化".to_string());
        }

        if let Some(msg) = error_msg {
            self.set_error(&msg);
            self.debug_error("settings", "save_local_settings_failed", &msg);
            false
        } else {
            self.debug_log("settings", "save_local_settings_success", "");
            // 设置也是全局搜索的数据源；只提交设置条目的增量更新，
            // 让常驻搜索 worker 的索引立即反映保存后的名称/描述。
            if !settings_updates.is_empty() {
                self.search_bridge().apply_updates(settings_updates);
            }
            true
        }
    }
}

impl SettingsBackendRust {
    /// 取走并清空五个 pending 通知（包装层每轮调用后 flush 一次）。
    fn take_pending(&self) -> (bool, bool, bool, bool, bool) {
        (
            self.settings_changed_pending.replace(false),
            self.theme_data_changed_pending.replace(false),
            self.save_requested_pending.replace(false),
            self.ai_enabled_changed_pending.replace(false),
            self.ai_available_changed_pending.replace(false),
        )
    }
}

/// 构造 QML 上下文属性用的设置后端，并注入 AppBackend 引用。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::SettingsBackend> {
    let mut backend = qobject::settings_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

impl qobject::SettingsBackend {
    fn flush_pending(mut self: Pin<&mut Self>) {
        let (settings, theme, save, ai_enabled, ai_available) = self.rust().take_pending();
        if settings {
            self.as_mut().settings_changed();
        }
        if theme {
            self.as_mut().theme_data_changed();
        }
        if save {
            self.as_mut().save_requested();
        }
        if ai_enabled {
            self.as_mut().ai_enabled_changed();
        }
        if ai_available {
            self.as_mut().ai_available_changed();
        }
    }
}

pub use qobject::SettingsBackend;

impl qobject::SettingsBackend {
    fn load_local_settings(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().load_local_settings();
        self.as_mut().flush_pending();
    }

    fn save_local_settings(mut self: Pin<&mut Self>) -> bool {
        let result = self.as_mut().rust_mut().save_local_settings();
        self.as_mut().flush_pending();
        result
    }

    fn debounced_save_local_settings(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().debounced_save_local_settings();
        self.as_mut().flush_pending();
    }

    fn do_save_local_settings(mut self: Pin<&mut Self>) -> bool {
        let result = self.as_mut().rust_mut().do_save_local_settings();
        self.as_mut().flush_pending();
        result
    }

    fn flush_pending_settings_save(mut self: Pin<&mut Self>) -> bool {
        let result = self.as_mut().rust_mut().flush_pending_settings_save();
        self.as_mut().flush_pending();
        result
    }

    fn desktop_layout_json(&self) -> qobject::QString {
        let text: String = self.rust().desktop_layout_json().into();
        text.into()
    }

    fn set_desktop_pane_width(mut self: Pin<&mut Self>, page_key: qobject::QString, side: qobject::QString, value: f64) {
        let page_key: qmetaobject::QString = String::from(&page_key).into();
        let side: qmetaobject::QString = String::from(&side).into();
        self.as_mut().rust_mut().set_desktop_pane_width(page_key, side, value);
        self.as_mut().flush_pending();
    }

    fn set_desktop_pane_collapsed(mut self: Pin<&mut Self>, page_key: qobject::QString, part: qobject::QString, collapsed: bool) {
        let page_key: qmetaobject::QString = String::from(&page_key).into();
        let part: qmetaobject::QString = String::from(&part).into();
        self.as_mut().rust_mut().set_desktop_pane_collapsed(page_key, part, collapsed);
        self.as_mut().flush_pending();
    }

    fn export_diagnostics_pack(&self) -> qobject::QString {
        let text: String = self.rust().export_diagnostics_pack().into();
        text.into()
    }

    fn clear_logs(&self) -> qobject::QString {
        let text: String = self.rust().clear_logs().into();
        text.into()
    }

    fn copy_device_info(&self) -> qobject::QString {
        let text: String = self.rust().copy_device_info().into();
        text.into()
    }

    fn open_log_directory(&self) -> qobject::QString {
        let text: String = self.rust().open_log_directory().into();
        text.into()
    }

    fn copy_text_to_clipboard(mut self: Pin<&mut Self>, text: qobject::QString) -> qobject::QString {
        let text: qmetaobject::QString = String::from(&text).into();
        let result = self.as_mut().rust_mut().copy_text_to_clipboard(text);
        self.as_mut().flush_pending();
        let result_text: String = result.into();
        result_text.into()
    }

    fn list_builtin_themes_json(&self) -> qobject::QString {
        let text: String = self.rust().list_builtin_themes_json().into();
        text.into()
    }

    fn refresh_theme_data(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().refresh_theme_data();
        self.as_mut().flush_pending();
    }

}

// Issue #1072：属性 getter/setter 的 QObject 侧包装（业务实现仍在 SettingsBackendRust）。
impl qobject::SettingsBackend {
    fn setting_font_size(&self) -> f32 {
        self.rust().setting_font_size()
    }

    fn setting_line_spacing(&self) -> f32 {
        self.rust().setting_line_spacing()
    }

    fn setting_auto_save_enabled(&self) -> bool {
        self.rust().setting_auto_save_enabled()
    }

    fn setting_auto_save_delay_ms(&self) -> u32 {
        self.rust().setting_auto_save_delay_ms()
    }

    fn setting_auto_indent_enabled(&self) -> bool {
        self.rust().setting_auto_indent_enabled()
    }

    fn setting_auto_indent_width(&self) -> f32 {
        self.rust().setting_auto_indent_width()
    }

    fn setting_appearance_mode(&self) -> qobject::QString {
        let text: String = self.rust().setting_appearance_mode().into();
        text.into()
    }

    fn setting_selected_builtin_theme_id(&self) -> qobject::QString {
        let text: String = self.rust().setting_selected_builtin_theme_id().into();
        text.into()
    }

    fn setting_typing_animation_enabled(&self) -> bool {
        self.rust().setting_typing_animation_enabled()
    }

    fn setting_smooth_cursor_enabled(&self) -> bool {
        self.rust().setting_smooth_cursor_enabled()
    }

    fn setting_typing_animation_duration_ms(&self) -> u32 {
        self.rust().setting_typing_animation_duration_ms()
    }

    fn setting_smooth_cursor_duration_ms(&self) -> u32 {
        self.rust().setting_smooth_cursor_duration_ms()
    }

    fn setting_coordinated_text_cursor_animation_enabled(&self) -> bool {
        self.rust().setting_coordinated_text_cursor_animation_enabled()
    }

    fn ai_available(&self) -> bool {
        self.rust().ai_available()
    }

    fn ai_enabled(&self) -> bool {
        self.rust().ai_enabled()
    }

    fn setting_desktop_sidebar_width(&self) -> f64 {
        self.rust().setting_desktop_sidebar_width()
    }

    fn setting_desktop_tool_pane_width(&self) -> f64 {
        self.rust().setting_desktop_tool_pane_width()
    }

    fn setting_desktop_editor_width(&self) -> f64 {
        self.rust().setting_desktop_editor_width()
    }

    fn setting_diagnostics_enabled(&self) -> bool {
        self.rust().setting_diagnostics_enabled()
    }

    fn setting_diagnostics_verbose(&self) -> bool {
        self.rust().setting_diagnostics_verbose()
    }

    fn set_setting_font_size(mut self: Pin<&mut Self>, value: f32) {
        self.as_mut().rust_mut().set_setting_font_size(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_line_spacing(mut self: Pin<&mut Self>, value: f32) {
        self.as_mut().rust_mut().set_setting_line_spacing(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_auto_save_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_auto_save_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_auto_save_delay_ms(mut self: Pin<&mut Self>, value: u32) {
        self.as_mut().rust_mut().set_setting_auto_save_delay_ms(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_auto_indent_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_auto_indent_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_auto_indent_width(mut self: Pin<&mut Self>, value: f32) {
        self.as_mut().rust_mut().set_setting_auto_indent_width(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_appearance_mode(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().set_setting_appearance_mode(String::from(&value).into());
        self.as_mut().flush_pending();
    }

    fn set_setting_selected_builtin_theme_id(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().set_setting_selected_builtin_theme_id(String::from(&value).into());
        self.as_mut().flush_pending();
    }

    fn set_setting_typing_animation_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_typing_animation_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_smooth_cursor_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_smooth_cursor_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_typing_animation_duration_ms(mut self: Pin<&mut Self>, value: u32) {
        self.as_mut().rust_mut().set_setting_typing_animation_duration_ms(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_smooth_cursor_duration_ms(mut self: Pin<&mut Self>, value: u32) {
        self.as_mut().rust_mut().set_setting_smooth_cursor_duration_ms(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_coordinated_text_cursor_animation_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_coordinated_text_cursor_animation_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_ai_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_ai_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_desktop_sidebar_width(mut self: Pin<&mut Self>, value: f64) {
        self.as_mut().rust_mut().set_setting_desktop_sidebar_width(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_desktop_tool_pane_width(mut self: Pin<&mut Self>, value: f64) {
        self.as_mut().rust_mut().set_setting_desktop_tool_pane_width(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_desktop_editor_width(mut self: Pin<&mut Self>, value: f64) {
        self.as_mut().rust_mut().set_setting_desktop_editor_width(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_diagnostics_enabled(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_diagnostics_enabled(value);
        self.as_mut().flush_pending();
    }

    fn set_setting_diagnostics_verbose(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().set_setting_diagnostics_verbose(value);
        self.as_mut().flush_pending();
    }

}

/// 确定诊断包导出目录
///
/// Issue #803: 统一导出到 `~/.sujianxiezuo/diagnostics/exports/`，不再优先 workspace
/// 路径，也不再回退到 `~/.local/share/sujian/diagnostics`。这样导出包和启动日志、
/// 运行时日志、崩溃日志同居一个诊断根目录，用户查找和排查更一致。
///
/// 参数 `app_data_root` 保留以维持调用方签名（`export_diagnostics_pack` 仍传），
/// 但不再使用。
fn determine_export_dir(_app_data_root: &std::path::Path) -> std::path::PathBuf {
    writer_platform_linux::diagnostics_export_dir()
}

/// 构造导出附件列表 — 平台采集器提供原始数据，脱敏和打包由 writer_diagnostics::export 接管。
///
/// 附件包含：
/// - `runtime_info.json`：Qt 运行时信息
/// - `system_info.json`：系统信息（QSysInfo）
/// - `device_info.json`：设备摘要
/// - `app_settings_sanitized.json`：设置快照（存在时）
/// - `sync_operation_state.json`：当前同步操作状态（含 target 进度，运行中才有）
/// - `full_sync_state.json`：全量同步持久状态
/// - `app_sync_state.json`：App target 同步状态（含 last_error）
/// - `sync_conflicts.json`：全局冲突摘要（只含路径语义和类型，不含正文/快照）
/// - `sync_runtime.json`：同步运行时状态（data root 脱敏，只保留 basename）
fn build_export_attachments(
    app: &AppBackend,
    app_data_root: &std::path::Path,
) -> Vec<writer_diagnostics::PlatformAttachment> {
    let mut attachments = Vec::new();

    // runtime_info.json
    if let Some(rt) = crate::backend::diagnostics::get_runtime_info() {
        let json = serde_json::json!({
            "qtRuntimeVersion": rt.qt_runtime_version,
            "qtBuildVersion": rt.qt_build_version,
            "qpaPlatform": rt.qpa_platform,
            "inputMethodModule": rt.input_method_module,
            "bundledQt": rt.bundled_qt,
            "packageType": rt.package_type,
            "rustcVersion": rt.rustc_version,
        });
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "runtime_info.json".to_string(),
            content: serde_json::to_string_pretty(&json)
                .unwrap_or_else(|_| "{}".to_string())
                .into_bytes(),
        });
    }

    // graphics_info.json（Issue #1029）：真实场景图后端 + 星图渲染统计。
    // 采样值直接来自 Qt，不根据 QPA 平台推断 GPU；统计只含计数，不含正文。
    let graphics_runtime: serde_json::Value =
        serde_json::from_str(&crate::app_main_cpp::graphics_runtime_info())
            .unwrap_or_else(|_| serde_json::json!({}));
    let render_stats: serde_json::Value =
        serde_json::from_str(&crate::native::starmap_render_statistics_json())
            .unwrap_or_else(|_| serde_json::json!({}));
    let graphics_json = serde_json::json!({
        "sceneGraph": graphics_runtime,
        "starmapRenderer": render_stats,
    });
    attachments.push(writer_diagnostics::PlatformAttachment {
        relative_path: "graphics_info.json".to_string(),
        content: serde_json::to_string_pretty(&graphics_json)
            .unwrap_or_else(|_| "{}".to_string())
            .into_bytes(),
    });

    // system_info.json
    if let Some(sys) = crate::backend::diagnostics::get_system_info() {
        let json = serde_json::json!({
            "productType": sys.product_type,
            "productVersion": sys.product_version,
            "prettyProductName": sys.pretty_product_name,
            "kernelType": sys.kernel_type,
            "kernelVersion": sys.kernel_version,
            "currentCpuArchitecture": sys.current_cpu_arch,
            "buildAbi": sys.build_abi,
            "xdgCurrentDesktop": sys.xdg_current_desktop,
            "xdgSessionType": sys.xdg_session_type,
        });
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "system_info.json".to_string(),
            content: serde_json::to_string_pretty(&json)
                .unwrap_or_else(|_| "{}".to_string())
                .into_bytes(),
        });
    }

    // device_info.json
    let device_json = device_info_json();
    attachments.push(writer_diagnostics::PlatformAttachment {
        relative_path: "device_info.json".to_string(),
        content: device_json.into_bytes(),
    });

    // app_settings_sanitized.json（设置快照，存在时才加入）
    let settings_path = app_data_root.join("app-meta/settings/settings.local.json");
    if let Ok(content) = std::fs::read_to_string(&settings_path) {
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "app_settings_sanitized.json".to_string(),
            content: content.into_bytes(),
        });
    }

    // Issue #763：先读取全局冲突摘要一次，复用于 sync_operation_state.json 的
    // counts.conflictCount 和 sync_conflicts.json，不为计数再扫第二遍项目。
    // core_api() 返回 None（无工作区）或读取失败时为 None，两者都跳过。
    let sync_conflicts_opt = app
        .core_api()
        .and_then(|api| api.list_all_sync_conflicts().ok());

    // Parse the serialized SyncOperationStateDto once so both exported attachments
    // share the same identity and status values. The DTO uses camelCase JSON keys.
    let operation_state =
        serde_json::from_str::<serde_json::Value>(&app.current_sync_operation_state).ok();
    let operation_id = operation_state
        .as_ref()
        .and_then(|state| state.get("operationId"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            (!app.current_sync_operation_id.is_empty())
                .then_some(app.current_sync_operation_id.as_str())
        });
    let operation_kind = operation_state
        .as_ref()
        .and_then(|state| state.get("operationKind"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            (!app.current_sync_operation_kind.is_empty())
                .then_some(app.current_sync_operation_kind.as_str())
        });
    let operation_status = operation_state
        .as_ref()
        .and_then(|state| state.get("statusCode"))
        .and_then(serde_json::Value::as_str);
    let core_attempt_started =
        operation_id.map(|id| app.sync_core_attempt_started_for_operation_id(id));

    // sync_operation_state.json — 当前同步操作状态（含 target 进度）。
    // current_sync_operation_state 是 Core SyncOperationStateDto 的 JSON 序列化。
    // 若有进度 sink（同步进行中），合并 currentTarget/finishedTargets/totalTargets。
    // 不自己发明格式，直接取 Core DTO 的 JSON；解析失败时原样输出，不丢信息。
    if !app.current_sync_operation_state.is_empty() {
        // Issue #763：无论是否有 progress sink，都解析 JSON 以写入真实 conflictCount。
        // 有 sink 时额外合并 currentTarget/finishedTargets/totalTargets。
        let content = match operation_state.clone() {
            Some(mut v) => {
                if let Some(obj) = v.as_object_mut() {
                    obj.insert(
                        "core_attempt_started".to_string(),
                        serde_json::json!(core_attempt_started),
                    );
                    // 合并 progress sink 的 target 进度（同步运行中才有）。
                    if let Some(ref sink) = app.current_sync_progress {
                        let progress = sink.snapshot();
                        obj.insert(
                            "currentTarget".to_string(),
                            serde_json::json!({
                                "targetRemotePrefix": progress.current_target_remote_prefix,
                                "projectId": progress.current_project_id,
                                "phase": progress.current_phase,
                            }),
                        );
                        obj.insert(
                            "finishedTargets".to_string(),
                            serde_json::json!(progress.finished_targets),
                        );
                        obj.insert(
                            "totalTargets".to_string(),
                            serde_json::json!(progress.total_targets),
                        );
                    }
                    // Issue #763：写入真实未解决冲突总数，复用已读取的
                    // list_all_sync_conflicts 结果，不为计数再扫第二遍项目。
                    if let Some(conflicts) = sync_conflicts_opt.as_ref() {
                        let conflict_count = u32::try_from(conflicts.len()).unwrap_or(u32::MAX);
                        if let Some(counts) = obj.get_mut("counts").and_then(|c| c.as_object_mut())
                        {
                            counts.insert(
                                "conflictCount".to_string(),
                                serde_json::json!(conflict_count),
                            );
                        }
                    }
                }
                serde_json::to_string_pretty(&v)
                    .unwrap_or_else(|_| app.current_sync_operation_state.clone())
            }
            None => app.current_sync_operation_state.clone(),
        };
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "sync_operation_state.json".to_string(),
            content: content.into_bytes(),
        });
    }

    // 持久历史仍保留为原始附件；同时复用同一份读取结果生成导出时摘要，
    // 避免用旧 overall_status 推断本轮是否真的发起了同步。
    let (full_sync_state, latest_sync_report, saved_sync_config) = app
        .core_api()
        .map(|api| {
            (
                api.load_full_sync_state().ok().flatten(),
                api.load_latest_full_sync_report().ok().flatten(),
                api.load_sync_config().ok(),
            )
        })
        .unwrap_or_default();

    // full_sync_state.json — 全量同步持久状态。
    if let Some(state) = full_sync_state.as_ref() {
        let json = serde_json::to_string_pretty(state).unwrap_or_else(|_| "{}".to_string());
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "full_sync_state.json".to_string(),
            content: json.into_bytes(),
        });
    }
    // last_sync_report.json — 最近一次报告，历史原件继续单独保留。
    if app.core_api().is_some() {
        let json = serde_json::to_string_pretty(&latest_sync_report)
            .unwrap_or_else(|_| "null".to_string());
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "last_sync_report.json".to_string(),
            content: json.into_bytes(),
        });
    }

    // app_sync_state.json — App target 同步状态（含 last_error），让诊断包脱敏流程统一处理。
    if let Some(api) = app.core_api() {
        if let Ok(state) = api.load_app_sync_state() {
            let json = serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".to_string());
            attachments.push(writer_diagnostics::PlatformAttachment {
                relative_path: "app_sync_state.json".to_string(),
                content: json.into_bytes(),
            });
        }
    }

    // sync_conflicts.json — 复用已读取的全局冲突摘要（AllSyncConflictEntryDto 只含
    // project_id/title/path/kind/created_at，不含正文/快照，安全）。
    if let Some(ref conflicts) = sync_conflicts_opt {
        let json = serde_json::to_string_pretty(conflicts).unwrap_or_else(|_| "[]".to_string());
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "sync_conflicts.json".to_string(),
            content: json.into_bytes(),
        });
    }

    // sync_runtime.json — 同步运行时状态。data root 绝对路径不进诊断包，只放 basename。
    let data_root_basename = std::path::Path::new(&app.current_data_root)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let exported_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let last_attempt_time = full_sync_state
        .as_ref()
        .and_then(|state| state.last_attempt_time);
    let last_success_time = full_sync_state
        .as_ref()
        .and_then(|state| state.last_success_time);
    let last_report_attempted_at = latest_sync_report
        .as_ref()
        .map(|report| report.attempted_at);
    let report_is_latest_attempt = match (last_attempt_time, last_report_attempted_at) {
        (Some(last_attempt), Some(report_attempt)) => Some(last_attempt == report_attempt),
        _ => None,
    };
    // Issue #983：导出当前构建实际读到的已保存自动同步配置与调度判定。
    // 开关是否真的生效以 Core 配置为准，不把 QML 未保存的表单值写进来。
    let saved_sync_remote_ready = saved_sync_config
        .as_ref()
        .map(|config| match config.provider_config.as_ref() {
            Some(writer_core::api::types::ProviderConfigDto::GitHub { remote_url, .. }) => {
                !remote_url.trim().is_empty()
            }
            Some(writer_core::api::types::ProviderConfigDto::GitHttps { remote_url, .. }) => {
                !remote_url.trim().is_empty()
            }
            None => false,
        })
        .unwrap_or(false);
    let auto_sync_effective_enabled = app.current_has_data_root
        && saved_sync_remote_ready
        && saved_sync_config
            .as_ref()
            .is_some_and(|config| {
                config.enabled
                    && config.auto_sync
                    && config.sync_interval_seconds > 0
                    && (!config.requires_access_token() || !app.current_sync_token.trim().is_empty())
            });
    let runtime = serde_json::json!({
        "syncInProgress": app.current_sync_in_progress,
        "operationId": operation_id,
        "syncStatus": app.current_sync_status,
        "workspaceGeneration": app.current_workspace_generation,
        "dataRootBasename": data_root_basename,
        "exported_at": exported_at,
        "sync_in_progress": app.current_sync_in_progress,
        "operation_id": operation_id,
        "operation_kind": operation_kind,
        "operation_status": operation_status,
        "core_attempt_started": core_attempt_started,
        "last_attempt_time": last_attempt_time,
        "last_success_time": last_success_time,
        "last_report_attempted_at": last_report_attempted_at,
        "report_is_latest_attempt": report_is_latest_attempt,
        "manual_sync_request_seen": app.manual_sync_request_seen_this_startup,
        "last_manual_sync_request_id": (!app.last_manual_sync_request_id.is_empty())
            .then_some(app.last_manual_sync_request_id.as_str()),
        "last_manual_sync_request_source": (!app.last_manual_sync_request_source.is_empty())
            .then_some(app.last_manual_sync_request_source.as_str()),
        "last_manual_sync_request_at": (app.last_manual_sync_request_at > 0)
            .then_some(app.last_manual_sync_request_at),
        "last_manual_sync_request_status": (!app.last_manual_sync_request_status.is_empty())
            .then_some(app.last_manual_sync_request_status.as_str()),
        "saved_sync_enabled": saved_sync_config.as_ref().map(|config| config.enabled),
        "saved_sync_auto_sync": saved_sync_config.as_ref().map(|config| config.auto_sync),
        "saved_sync_interval_seconds": saved_sync_config
            .as_ref()
            .map(|config| config.sync_interval_seconds),
        "saved_sync_remote_ready": saved_sync_remote_ready,
        "auto_sync_effective_enabled": auto_sync_effective_enabled,
        "auto_sync_last_decision_at": (app.last_auto_sync_decision_at > 0)
            .then_some(app.last_auto_sync_decision_at),
        "auto_sync_due": app.last_auto_sync_due,
        "auto_sync_skip_reason": (!app.last_auto_sync_skip_reason.is_empty())
            .then_some(app.last_auto_sync_skip_reason.as_str()),
        "auto_sync_last_dispatch_at": (app.last_auto_sync_dispatch_at > 0)
            .then_some(app.last_auto_sync_dispatch_at),
        "auto_sync_last_operation_id": (!app.last_auto_sync_operation_id.is_empty())
            .then_some(app.last_auto_sync_operation_id.as_str()),
        "auto_sync_last_failure_at": (app.last_auto_sync_failure_at > 0)
            .then_some(app.last_auto_sync_failure_at),
        "auto_sync_last_failure_reason": (!app.last_auto_sync_failure_reason.is_empty())
            .then_some(app.last_auto_sync_failure_reason.as_str()),
        // Issue #1073：区分“自动调度没启动成功”和“Core 已执行并返回终态”。
        "auto_sync_last_dispatch_failure_at": (app.last_auto_sync_failure_at > 0)
            .then_some(app.last_auto_sync_failure_at),
        "auto_sync_last_dispatch_failure_reason": (!app.last_auto_sync_failure_reason.is_empty())
            .then_some(app.last_auto_sync_failure_reason.as_str()),
        "last_core_sync_outcome_at": (app.last_core_sync_outcome_at > 0)
            .then_some(app.last_core_sync_outcome_at),
        "last_core_sync_outcome_status": (!app.last_core_sync_outcome_status.is_empty())
            .then_some(app.last_core_sync_outcome_status.as_str()),
        "last_core_sync_outcome_operation_id": (!app.last_core_sync_outcome_operation_id.is_empty())
            .then_some(app.last_core_sync_outcome_operation_id.as_str()),
        "last_actual_sync_started_at": (app.last_actual_sync_started_at > 0)
            .then_some(app.last_actual_sync_started_at),
    });
    attachments.push(writer_diagnostics::PlatformAttachment {
        relative_path: "sync_runtime.json".to_string(),
        content: serde_json::to_string_pretty(&runtime)
            .unwrap_or_else(|_| "{}".to_string())
            .into_bytes(),
    });

    // Issue #803: 把 startup/latest.log 和最近一次 history 启动日志作为诊断附件，
    // 交给现有 writer_diagnostics::export 打包，不另造第二套 zip 逻辑。这样导出包
    // 里直接包含最早期启动阶段记录，排查“启动闪退/卡在某阶段”时无需用户再手动找文件。
    let startup_dir = writer_platform_linux::startup_diagnostics_dir();
    let latest_log = startup_dir.join("latest.log");
    if let Ok(content) = std::fs::read(&latest_log) {
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "startup_latest.log".to_string(),
            content,
        });
    }
    // Issue #803 评论 5904892041：固定打包 last_failed.log（最近一次失败启动日志），
    // 不再用 mtime 猜失败。正常退出不覆盖 last_failed.log，所以它只在真正失败时存在。
    let last_failed_log = startup_dir.join("last_failed.log");
    if let Ok(content) = std::fs::read(&last_failed_log) {
        attachments.push(writer_diagnostics::PlatformAttachment {
            relative_path: "startup_last_failed.log".to_string(),
            content,
        });
    }

    attachments
}

/// 构造设备信息 JSON（平台采集器，不脱敏；脱敏由 Rust 后端在导出时接管）。
fn device_info_json() -> String {
    let os_type = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let os_name = "linux";

    let qt_version = crate::backend::diagnostics::get_qt_version()
        .unwrap_or("unknown")
        .to_string();
    let app_version = env!("CARGO_PKG_VERSION");

    let info = serde_json::json!({
        "platform": os_name,
        "osType": os_type,
        "arch": arch,
        "appVersion": app_version,
        "qtVersion": qt_version,
        "rustcVersion": "unknown",
    });

    serde_json::to_string_pretty(&info).unwrap_or_else(|_| "{}".to_string())
}
