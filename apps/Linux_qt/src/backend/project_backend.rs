// =============================================================================
// project_backend.rs — 作品、分卷及章节生命周期领域 QObject 后端适配层
// =============================================================================
//
// Issue #1072：本对象已迁到 CXX-Qt。它没有属性，只有 4 个信号和一批
// invokable；返回 QML 的业务结果统一是 QString JSON envelope（成功是
// ResultEnvelope，失败是字母短的错误 envelope），QML 在调用边界做一次
// JSON.parse，不再为 Qt JSON 对象维护 C++ 解析垫片。

use core::pin::Pin;
use cxx_qt::CxxQtType;

use super::*;
use crate::backend::AppRef;

#[path = "project_operations.rs"]
mod project_operations;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "project_backend_new"]
        fn make_unique() -> UniquePtr<ProjectBackend>;
    }

    extern "RustQt" {
        #[qobject]
        type ProjectBackend = super::ProjectBackendRust;

        #[qsignal]
        fn projects_reloaded(self: Pin<&mut ProjectBackend>);

        #[qsignal]
        fn selected_item_changed(self: Pin<&mut ProjectBackend>);

        #[qsignal]
        fn workspace_content_changed(self: Pin<&mut ProjectBackend>);

        #[qinvokable]
        fn get_app_state(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn get_selected_state(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn refresh_tree_model_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn get_tree_model_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn get_project_summaries_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn create_project(
            self: Pin<&mut ProjectBackend>,
            title: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn create_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            title: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn create_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            title: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_project_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_volume_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_chapter_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            action_id: QString,
        ) -> QString;

        #[qinvokable]
        fn create_new_volume(self: Pin<&mut ProjectBackend>, project_id: QString, title: QString);

        #[qinvokable]
        fn create_new_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            title: QString,
        );

        #[qinvokable]
        fn rename_project(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            new_title: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_project(self: Pin<&mut ProjectBackend>, project_id: QString);

        #[qinvokable]
        fn reorder_projects(self: Pin<&mut ProjectBackend>, ordered_ids_joined: QString);

        #[qinvokable]
        fn rename_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            new_title: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_volume(self: Pin<&mut ProjectBackend>, project_id: QString, volume_id: QString);

        #[qinvokable]
        fn reorder_volumes(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            ordered_ids_joined: QString,
        ) -> QString;

        #[qinvokable]
        fn rename_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            new_title: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        );

        #[qinvokable]
        fn reorder_chapters(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            ordered_ids_joined: QString,
        ) -> QString;

        #[qinvokable]
        fn move_chapter_to_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            source_volume_id: QString,
            target_volume_id: QString,
            chapter_id: QString,
            target_index: u32,
        ) -> QString;

        #[qinvokable]
        fn select_project(self: Pin<&mut ProjectBackend>, project_id: QString);

        #[qinvokable]
        fn select_volume(self: Pin<&mut ProjectBackend>, project_id: QString, volume_id: QString);

        #[qinvokable]
        fn select_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
        );
    }
}

/// QML 可见的作品/分卷/章节后端在 Rust 侧的状态。
#[derive(Default)]
pub struct ProjectBackendRust {
    app: AppRef,
}

impl ProjectBackendRust {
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
}

/// 构造 QML 上下文属性用的后端实例，并注入 AppBackend 引用。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::ProjectBackend> {
    let mut backend = qobject::project_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

// 迁移前这个名字由 backend::app_backend 与 backend 模块重新导出，保留通路。
pub use qobject::ProjectBackend;
/// qmetaobject 的 QString（AppBackend 侧）→ CXX-Qt 的 QString（QML 侧）。
fn to_qstring(value: qmetaobject::QString) -> qobject::QString {
    let text: String = value.into();
    text.into()
}

/// CXX-Qt 的 QString（QML 侧）→ qmetaobject 的 QString（AppBackend 侧）。
fn from_qstring(value: qobject::QString) -> qmetaobject::QString {
    let text = String::from(&value);
    text.into()
}

/// JSON 字符串类的 invokable 统一出口：成功给 JSON，失败给借用冲突错误 JSON。
fn json_string_or_borrow_error(
    result: Result<qmetaobject::QString, crate::backend::AppBorrowError>,
) -> qobject::QString {
    to_qstring(
        result.unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into()),
    )
}

impl qobject::ProjectBackend {
    fn emit_changed(mut self: Pin<&mut Self>) {
        self.as_mut().projects_reloaded();
        self.as_mut().selected_item_changed();
        self.as_mut().workspace_content_changed();
    }
    // Issue #765：只读 snapshot — 不调用 reload_tree，直接序列化 cached_tree_json。
    fn get_app_state(self: Pin<&mut Self>) -> qobject::QString {
        let state = self.rust().with_app(|app| app.get_app_state_json());
        json_string_or_borrow_error(state)
    }

    /// 轻量选中态读取：选中项变化时 QML 只刷新 appState.selected，不重解析整棵树。
    fn get_selected_state(self: Pin<&mut Self>) -> qobject::QString {
        let state = self.rust().with_app(|app| app.get_selected_state_json());
        json_string_or_borrow_error(state)
    }

    fn refresh_tree_model_json(mut self: Pin<&mut Self>) -> qobject::QString {
        let result = self
            .rust()
            .with_app_mut(|app| app.refresh_tree_model_json());
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn get_tree_model_json(self: Pin<&mut Self>) -> qobject::QString {
        json_string_or_borrow_error(self.rust().with_app(|app| app.get_tree_model_json()))
    }
    fn get_project_summaries_json(self: Pin<&mut Self>) -> qobject::QString {
        json_string_or_borrow_error(self.rust().with_app(|app| app.get_project_summaries_json()))
    }

    fn create_project(
        mut self: Pin<&mut Self>,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.create_project_json(from_qstring(title), from_qstring(action_id))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn create_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.create_volume_json(
                from_qstring(project_id),
                from_qstring(title),
                from_qstring(action_id),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn create_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.create_chapter_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(title),
                from_qstring(action_id),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }
    fn delete_project_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.delete_project_json(from_qstring(project_id), from_qstring(action_id))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn delete_volume_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.delete_volume_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(action_id),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn delete_chapter_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.delete_chapter_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(chapter_id),
                from_qstring(action_id),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn create_new_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        title: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) =
                    app.create_new_volume(from_qstring(project_id), from_qstring(title))
                {
                    app.set_error(&format!("创建分卷失败: {error}"));
                }
            })
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    fn create_new_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        title: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) = app.create_new_chapter(
                    from_qstring(project_id),
                    from_qstring(volume_id),
                    from_qstring(title),
                ) {
                    app.set_error(&format!("创建章节失败: {error}"));
                }
            })
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    fn rename_project(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        new_title: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.rename_project_json(from_qstring(project_id), from_qstring(new_title))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn delete_project(mut self: Pin<&mut Self>, project_id: qobject::QString) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) = app.delete_project(from_qstring(project_id)) {
                    app.set_error(&format!("删除作品失败: {error}"));
                }
            })
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    fn reorder_projects(mut self: Pin<&mut Self>, ordered_ids_joined: qobject::QString) {
        if self
            .rust()
            .with_app_mut(|app| app.reorder_projects(from_qstring(ordered_ids_joined)))
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    fn rename_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        new_title: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.rename_volume_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(new_title),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn delete_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) =
                    app.delete_volume(from_qstring(project_id), from_qstring(volume_id))
                {
                    app.set_error(&format!("删除分卷失败: {error}"));
                }
            })
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    /// Issue #1051：排序返回可判定成功/失败的结果对象；只有 Core 真正落盘成功
    /// 才发 changed 让左树刷新，失败时保留原顺序。
    fn reorder_volumes(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        ordered_ids_joined: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.reorder_volumes_json(from_qstring(project_id), from_qstring(ordered_ids_joined))
        });
        match result {
            Ok((json, success)) => {
                if success {
                    self.as_mut().emit_changed();
                }
                to_qstring(json)
            }
            Err(_) => crate::backend::json_utils::borrow_conflict_error_json().into(),
        }
    }

    fn rename_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        new_title: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.rename_chapter_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(chapter_id),
                from_qstring(new_title),
            )
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn delete_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) = app.delete_chapter(
                    from_qstring(project_id),
                    from_qstring(volume_id),
                    from_qstring(chapter_id),
                ) {
                    app.set_error(&format!("删除章节失败: {error}"));
                }
            })
            .is_ok()
        {
            self.as_mut().emit_changed();
        }
    }

    /// Issue #1051：卷内章节排序，返回可判定成功/失败的结果对象。
    fn reorder_chapters(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        ordered_ids_joined: qobject::QString,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.reorder_chapters_json(
                from_qstring(project_id),
                from_qstring(volume_id),
                from_qstring(ordered_ids_joined),
            )
        });
        match result {
            Ok((json, success)) => {
                if success {
                    self.as_mut().emit_changed();
                }
                to_qstring(json)
            }
            Err(_) => crate::backend::json_utils::borrow_conflict_error_json().into(),
        }
    }

    /// Issue #1051：跨卷移动章节，返回可判定成功/失败的结果对象。
    fn move_chapter_to_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        source_volume_id: qobject::QString,
        target_volume_id: qobject::QString,
        chapter_id: qobject::QString,
        target_index: u32,
    ) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| {
            app.move_chapter_to_volume_json(
                from_qstring(project_id),
                from_qstring(source_volume_id),
                from_qstring(target_volume_id),
                from_qstring(chapter_id),
                target_index,
            )
        });
        match result {
            Ok((json, success)) => {
                if success {
                    self.as_mut().emit_changed();
                }
                to_qstring(json)
            }
            Err(_) => crate::backend::json_utils::borrow_conflict_error_json().into(),
        }
    }

    fn select_project(mut self: Pin<&mut Self>, project_id: qobject::QString) {
        if self
            .rust()
            .with_app_mut(|app| app.select_project(from_qstring(project_id)))
            .is_ok()
        {
            self.as_mut().selected_item_changed();
        }
    }

    fn select_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                app.select_volume(from_qstring(project_id), from_qstring(volume_id))
            })
            .is_ok()
        {
            self.as_mut().selected_item_changed();
        }
    }

    fn select_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                app.select_chapter(
                    from_qstring(project_id),
                    from_qstring(volume_id),
                    from_qstring(chapter_id),
                )
            })
            .is_ok()
        {
            self.as_mut().selected_item_changed();
        }
    }
}
