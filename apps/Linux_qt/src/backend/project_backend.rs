// =============================================================================
// project_backend.rs — 作品、分卷及章节生命周期领域 QObject 后端适配层
// =============================================================================
//
// Issue #1072：本对象已迁到 CXX-Qt。它没有属性，只有 4 个信号和一批
// invokable；返回值仍保持原来的 QJsonObject 契约，QML 调用点不用改。
// QJsonObject 由 src/backend/cxxqt_json_bridge.cpp 的解析垫片构造
// （cxx-qt-lib 没有“JSON 文本 → QJsonObject”的入口）。

use core::pin::Pin;
use cxx_qt::CxxQtType;

use super::*;
use crate::backend::AppRef;

#[path = "project_operations.rs"]
mod project_operations;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qjsonarray.h");
        include!("cxx-qt-lib/qjsonobject.h");
        include!("cxx-qt-lib/qstring.h");
        include!("src/backend/cxxqt_json_bridge.h");

        type QString = cxx_qt_lib::QString;
        type QJsonObject = cxx_qt_lib::QJsonObject;
        type QJsonArray = cxx_qt_lib::QJsonArray;

        /// JSON 文本 → QJsonObject / QJsonArray；空串或非法 JSON 返回空值。
        ///
        /// Issue #1072：这两行 C++ 垫片只在本 bridge 里声明一次，其它迁移域的
        /// bridge 复用这里的 Rust 包装（同一 crate 内重复声明会产生重复符号）。
        #[rust_name = "parse_json_object"]
        fn sujian_cxxqt_json_parse_object(json: &CxxString) -> QJsonObject;
        #[rust_name = "parse_json_array"]
        fn sujian_cxxqt_json_parse_array(json: &CxxString) -> QJsonArray;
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
        fn refresh_app_state(self: Pin<&mut ProjectBackend>) -> QJsonObject;

        #[qinvokable]
        fn get_app_state(self: Pin<&mut ProjectBackend>) -> QJsonObject;

        #[qinvokable]
        fn refresh_tree_model_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn get_tree_model_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn get_tree_model(self: Pin<&mut ProjectBackend>) -> QJsonObject;

        #[qinvokable]
        fn get_project_summaries_json(self: Pin<&mut ProjectBackend>) -> QString;

        #[qinvokable]
        fn create_project(
            self: Pin<&mut ProjectBackend>,
            title: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn create_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            title: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn create_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            title: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn select_tree_item(
            self: Pin<&mut ProjectBackend>,
            item_type: QString,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn delete_project_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn delete_volume_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn delete_chapter_result(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            action_id: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn create_new_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            title: QString,
        );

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
        ) -> QJsonObject;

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
        ) -> QJsonObject;

        #[qinvokable]
        fn delete_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
        );

        #[qinvokable]
        fn reorder_volumes(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            ordered_ids_joined: QString,
        ) -> QJsonObject;

        #[qinvokable]
        fn rename_chapter(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
            chapter_id: QString,
            new_title: QString,
        ) -> QJsonObject;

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
        ) -> QJsonObject;

        #[qinvokable]
        fn move_chapter_to_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            source_volume_id: QString,
            target_volume_id: QString,
            chapter_id: QString,
            target_index: u32,
        ) -> QJsonObject;

        #[qinvokable]
        fn select_project(self: Pin<&mut ProjectBackend>, project_id: QString);

        #[qinvokable]
        fn select_volume(
            self: Pin<&mut ProjectBackend>,
            project_id: QString,
            volume_id: QString,
        );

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

/// JSON 文本 → QJsonObject。空串/非法 JSON 得到空对象，与
/// `json_utils::qjson_object_from_json` 的容错语义一致。
fn parse_json(json: &str) -> qobject::QJsonObject {
    parse_json_object_text(json)
}

/// JSON 文本 → QJsonObject（供其它迁移域复用，避免重复声明 C++ 垫片）。
pub(crate) fn parse_json_object_text(json: &str) -> qobject::QJsonObject {
    cxx::let_cxx_string!(raw = json);
    qobject::parse_json_object(&raw)
}

/// JSON 文本 → QJsonArray（同上）。
pub(crate) fn parse_json_array_text(json: &str) -> qobject::QJsonArray {
    cxx::let_cxx_string!(raw = json);
    qobject::parse_json_array(&raw)
}

/// 把 AppBackend 返回的 JSON 字符串（或借用冲突错误）转成返回值。
fn success_json_or_borrow_error(
    result: Result<qmetaobject::QString, crate::backend::AppBorrowError>,
) -> qobject::QJsonObject {
    match result {
        Ok(json) => parse_json(&json.to_string()),
        Err(_) => parse_json(&crate::backend::json_utils::borrow_conflict_error_json()),
    }
}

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

    fn refresh_app_state(mut self: Pin<&mut Self>) -> qobject::QJsonObject {
        let state = self.rust().with_app_mut(|app| app.refresh_app_state_json());
        success_json_or_borrow_error(state)
    }

    // Issue #765：只读 snapshot — 不调用 reload_tree，直接序列化 cached_tree_json。
    fn get_app_state(mut self: Pin<&mut Self>) -> qobject::QJsonObject {
        let state = self.rust().with_app(|app| app.get_app_state_json());
        success_json_or_borrow_error(state)
    }

    fn refresh_tree_model_json(mut self: Pin<&mut Self>) -> qobject::QString {
        let result = self.rust().with_app_mut(|app| app.refresh_tree_model_json());
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        json_string_or_borrow_error(result)
    }

    fn get_tree_model_json(mut self: Pin<&mut Self>) -> qobject::QString {
        json_string_or_borrow_error(self.rust().with_app(|app| app.get_tree_model_json()))
    }

    fn get_tree_model(mut self: Pin<&mut Self>) -> qobject::QJsonObject {
        match self.rust().with_app(|app| app.get_tree_model_json()) {
            Ok(json) => parse_json(&json.to_string()),
            Err(_) => parse_json(&crate::backend::json_utils::borrow_conflict_error_json()),
        }
    }

    fn get_project_summaries_json(mut self: Pin<&mut Self>) -> qobject::QString {
        json_string_or_borrow_error(
            self.rust().with_app(|app| app.get_project_summaries_json()),
        )
    }

    fn create_project(
        mut self: Pin<&mut Self>,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
        let result = self
            .rust()
            .with_app_mut(|app| app.create_project_json(from_qstring(title), from_qstring(action_id)));
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
    }

    fn create_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
        let result = self.rust().with_app_mut(|app| {
            app.create_volume_json(from_qstring(project_id), from_qstring(title), from_qstring(action_id))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
    }

    fn create_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        title: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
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
        success_json_or_borrow_error(result)
    }

    fn select_tree_item(
        mut self: Pin<&mut Self>,
        item_type: qobject::QString,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        _action_id: qobject::QString,
    ) -> qobject::QJsonObject {
        let item_type = String::from(item_type);
        let result = match item_type.as_str() {
            "project" => self
                .rust()
                .with_app_mut(|app| app.select_project(from_qstring(project_id))),
            "volume" => self
                .rust()
                .with_app_mut(|app| app.select_volume(from_qstring(project_id), from_qstring(volume_id))),
            "chapter" => self.rust().with_app_mut(|app| {
                app.select_chapter(from_qstring(project_id), from_qstring(volume_id), from_qstring(chapter_id))
            }),
            _ => Ok(()),
        };
        if result.is_ok() {
            self.as_mut().selected_item_changed();
            let envelope = writer_core::api::ResultEnvelope::success(serde_json::json!({}));
            parse_json(&envelope.to_json_string())
        } else {
            parse_json(&crate::backend::json_utils::borrow_conflict_error_json())
        }
    }

    fn delete_project_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
        let result = self
            .rust()
            .with_app_mut(|app| app.delete_project_json(from_qstring(project_id), from_qstring(action_id)));
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
    }

    fn delete_volume_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
        let result = self.rust().with_app_mut(|app| {
            app.delete_volume_json(from_qstring(project_id), from_qstring(volume_id), from_qstring(action_id))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
    }

    fn delete_chapter_result(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        action_id: qobject::QString,
    ) -> qobject::QJsonObject {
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
        success_json_or_borrow_error(result)
    }

    fn create_new_volume(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        title: qobject::QString,
    ) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) = app.create_new_volume(from_qstring(project_id), from_qstring(title)) {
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
                if let Err(error) =
                    app.create_new_chapter(from_qstring(project_id), from_qstring(volume_id), from_qstring(title))
                {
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
    ) -> qobject::QJsonObject {
        let result = self
            .rust()
            .with_app_mut(|app| app.rename_project_json(from_qstring(project_id), from_qstring(new_title)));
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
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
    ) -> qobject::QJsonObject {
        let result = self.rust().with_app_mut(|app| {
            app.rename_volume_json(from_qstring(project_id), from_qstring(volume_id), from_qstring(new_title))
        });
        if result.is_ok() {
            self.as_mut().emit_changed();
        }
        success_json_or_borrow_error(result)
    }

    fn delete_volume(mut self: Pin<&mut Self>, project_id: qobject::QString, volume_id: qobject::QString) {
        if self
            .rust()
            .with_app_mut(|app| {
                if let Err(error) = app.delete_volume(from_qstring(project_id), from_qstring(volume_id)) {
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
    ) -> qobject::QJsonObject {
        let result = self.rust().with_app_mut(|app| {
            app.reorder_volumes_json(from_qstring(project_id), from_qstring(ordered_ids_joined))
        });
        match result {
            Ok((json, success)) => {
                if success {
                    self.as_mut().emit_changed();
                }
                parse_json(&json.to_string())
            }
            Err(_) => parse_json(&crate::backend::json_utils::borrow_conflict_error_json()),
        }
    }

    fn rename_chapter(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        volume_id: qobject::QString,
        chapter_id: qobject::QString,
        new_title: qobject::QString,
    ) -> qobject::QJsonObject {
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
        success_json_or_borrow_error(result)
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
                if let Err(error) =
                    app.delete_chapter(from_qstring(project_id), from_qstring(volume_id), from_qstring(chapter_id))
                {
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
    ) -> qobject::QJsonObject {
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
                parse_json(&json.to_string())
            }
            Err(_) => parse_json(&crate::backend::json_utils::borrow_conflict_error_json()),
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
    ) -> qobject::QJsonObject {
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
                parse_json(&json.to_string())
            }
            Err(_) => parse_json(&crate::backend::json_utils::borrow_conflict_error_json()),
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
            .with_app_mut(|app| app.select_volume(from_qstring(project_id), from_qstring(volume_id)))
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
                app.select_chapter(from_qstring(project_id), from_qstring(volume_id), from_qstring(chapter_id))
            })
            .is_ok()
        {
            self.as_mut().selected_item_changed();
        }
    }
}
