// =============================================================================
// starmap_backend.rs — 星图领域 QObject 后端适配层
// =============================================================================
//
// 引用了什么：
// - super::*：引入 AppBackend 核心后端的全部方法与结构体。
// - crate::backend::AppRef：用于安全访问全局 AppBackend 指针以读取/更新星图数据。
//
// 干什么的：
// - 实现 StarMapBackend 结构体，作为 QML 中 "starmapBackend" 对象的桥梁。
// - 提供星图管理交互（starmap_bridge::*），包括获取列表、新建、重命名、物理删除、作品绑定解绑。
// - 负责星图二维大画布节点（Nodes）的添加/更新/删除、连接线（Edges）的增删改查。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/mod.rs 引用，用于实例化星图后端并绑定为 QML 全局上下文属性。
// =============================================================================

use super::*;
use crate::backend::AppRef;

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "starmap_backend_new"]
        fn make_unique() -> UniquePtr<StarMapBackend>;
    }

    extern "RustQt" {
        #[qobject]
        type StarMapBackend = super::StarMapBackendRust;

        #[qsignal]
        fn starmap_preview_graph_ready(
            self: Pin<&mut StarMapBackend>,
            request_id: u32,
            starmap_id: QString,
            graph_revision: QString,
            graph_json: QString,
        );

        #[qsignal]
        fn starmap_preview_ready(
            self: Pin<&mut StarMapBackend>,
            request_id: u32,
            starmap_id: QString,
            graph_revision: QString,
            snapshot_json: QString,
        );

        #[qsignal]
        fn starmap_preview_failed(
            self: Pin<&mut StarMapBackend>,
            request_id: u32,
            starmap_id: QString,
            message: QString,
        );

        #[qsignal]
        fn starmap_preview_invalidated(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            revision: u64,
        );

        #[qinvokable]
        fn list_starmaps_json(&self) -> QString;

        #[qinvokable]
        fn list_starmaps(&self) -> QString;

        #[qinvokable]
        fn list_root_starmaps_json(&self) -> QString;

        #[qinvokable]
        fn list_root_starmaps(&self) -> QString;

        #[qinvokable]
        fn starmap_cover_counts_json(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn starmap_child_ids_json(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn list_starmaps_for_project_json(&self, project_id: QString) -> QString;

        #[qinvokable]
        fn get_starmap_json(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn create_starmap_json(
            self: Pin<&mut StarMapBackend>,
            title: QString,
            description: QString,
            accent_color: QString,
        ) -> QString;

        #[qinvokable]
        fn create_starmap(
            self: Pin<&mut StarMapBackend>,
            title: QString,
            description: QString,
            accent_color: QString,
        ) -> QString;

        #[qinvokable]
        fn rename_starmap_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            new_title: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_json(self: Pin<&mut StarMapBackend>, starmap_id: QString) -> QString;

        #[qinvokable]
        fn delete_starmap(self: Pin<&mut StarMapBackend>, starmap_id: QString) -> QString;

        #[qinvokable]
        fn bind_starmap_to_project_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            project_id: QString,
        ) -> QString;

        #[qinvokable]
        fn set_main_starmap_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            project_id: QString,
        ) -> QString;

        #[qinvokable]
        fn get_main_starmap_json(&self, project_id: QString) -> QString;

        #[qinvokable]
        fn unbind_starmap_json(self: Pin<&mut StarMapBackend>, starmap_id: QString) -> QString;

        #[qinvokable]
        fn list_starmap_library_json(&self, scope_json: QString) -> QString;

        #[qinvokable]
        fn show_starmap_library_asset_json(
            self: Pin<&mut StarMapBackend>,
            target_json: QString,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_library_folder_json(
            self: Pin<&mut StarMapBackend>,
            scope_json: QString,
            parent_folder_id: QString,
            name: QString,
        ) -> QString;

        #[qinvokable]
        fn move_starmap_library_entry_json(
            self: Pin<&mut StarMapBackend>,
            entry_id: QString,
            scope_json: QString,
            parent_folder_id: QString,
        ) -> QString;

        #[qinvokable]
        fn add_starmap_node_reference_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            asset_id: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn add_starmap_reference_json(
            self: Pin<&mut StarMapBackend>,
            host_starmap_id: QString,
            target_starmap_id: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn copy_starmap_library_asset_json(
            self: Pin<&mut StarMapBackend>,
            target_json: QString,
            scope_json: QString,
            title: QString,
        ) -> QString;

        #[qinvokable]
        fn list_starmap_asset_references_json(&self, target_json: QString) -> QString;

        #[qinvokable]
        fn delete_starmap_library_asset_json(
            self: Pin<&mut StarMapBackend>,
            target_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_node_assets_json(
            self: Pin<&mut StarMapBackend>,
            asset_ids_json: QString,
        ) -> QString;

        #[qinvokable]
        fn release_starmap_library_asset_json(
            self: Pin<&mut StarMapBackend>,
            target_json: QString,
        ) -> QString;

        #[qinvokable]
        fn detach_starmap_node_instance_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
        ) -> QString;

        #[qinvokable]
        fn remove_starmap_instance_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
            is_embed: bool,
        ) -> QString;

        #[qinvokable]
        fn get_starmap_graph_json(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn workspace_changes_since_json(&self, offset: u64) -> QString;

        #[qinvokable]
        fn get_starmap_graph(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn resolve_starmap_path_json(
            &self,
            root_starmap_id: QString,
            segments_json: QString,
        ) -> QString;

        #[qinvokable]
        fn resolve_starmap_path(&self, root_starmap_id: QString, segments_json: QString)
            -> QString;

        #[qinvokable]
        fn resolve_starmap_navigation_json(
            &self,
            root_starmap_id: QString,
            segments_json: QString,
        ) -> QString;

        #[qinvokable]
        fn resolve_starmap_navigation(
            &self,
            root_starmap_id: QString,
            segments_json: QString,
        ) -> QString;

        #[qinvokable]
        fn enter_starmap_embed_json(
            &self,
            root_starmap_id: QString,
            segments_json: QString,
            instance_id: QString,
        ) -> QString;

        #[qinvokable]
        fn enter_starmap_embed(
            &self,
            root_starmap_id: QString,
            segments_json: QString,
            instance_id: QString,
        ) -> QString;

        #[qinvokable]
        fn exit_starmap_canvas_json(&self, route_json: QString) -> QString;

        #[qinvokable]
        fn exit_starmap_canvas(&self, route_json: QString) -> QString;

        #[qinvokable]
        fn plan_cross_layer_connection_json(
            &self,
            from_path_json: QString,
            to_path_json: QString,
        ) -> QString;

        #[qinvokable]
        fn plan_cross_layer_connection(
            &self,
            from_path_json: QString,
            to_path_json: QString,
        ) -> QString;

        #[qinvokable]
        fn project_ancestor_starmap_edges(&self, root: QString, segments: QString) -> QString;

        #[qinvokable]
        fn note_starmap_operation(&self, starmap_id: QString);

        #[qinvokable]
        fn replay_starmap_proof_object(&self, request_json: QString) -> QString;

        #[qinvokable]
        fn export_starmap_proof_object(&self, starmap_id: QString, device_id: QString) -> QString;

        #[qinvokable]
        fn create_starmap_node_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            title: QString,
            kind: QString,
            body: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_node(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            title: QString,
            kind: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_node_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            node_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_node(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            node_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_node_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            node_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_node(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            node_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_edge_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            from_node_id: QString,
            to_node_id: QString,
            kind: QString,
            label: QString,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_edge(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            from_node_id: QString,
            to_node_id: QString,
            kind: QString,
            label: QString,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_edge_with_paths_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            from_path_json: QString,
            to_path_json: QString,
            kind: QString,
            label: QString,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_edge_with_paths(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            from_path_json: QString,
            to_path_json: QString,
            kind: QString,
            label: QString,
            reserved_id: QString,
        ) -> QString;

        #[qinvokable]
        fn reserve_starmap_edge_id(&self) -> QString;

        #[qinvokable]
        fn route_starmap_overview_edges(&self, input: QString) -> QString;

        #[qinvokable]
        fn update_starmap_edge_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            edge_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_edge(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            edge_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_edge_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            edge_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_edge(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            edge_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_embed_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            target_starmap_id: QString,
            label: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_embed(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            target_starmap_id: QString,
            label: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn embed_existing_starmap_json(
            self: Pin<&mut StarMapBackend>,
            host_starmap_id: QString,
            child_starmap_id: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn embed_existing_starmap(
            self: Pin<&mut StarMapBackend>,
            host_starmap_id: QString,
            child_starmap_id: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_child_embed_json(
            self: Pin<&mut StarMapBackend>,
            host_starmap_id: QString,
            title: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn create_starmap_child_embed(
            self: Pin<&mut StarMapBackend>,
            host_starmap_id: QString,
            title: QString,
            x: f64,
            y: f64,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_embed_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_embed(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_embed_json(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_embed(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            instance_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn compute_edge_renders_json(
            &self,
            graph_json: QString,
            nodes_json: QString,
            embeds_json: QString,
        ) -> QString;

        #[qinvokable]
        fn compute_edge_renders(
            &self,
            graph_json: QString,
            nodes_json: QString,
            embeds_json: QString,
        ) -> QString;

        #[qinvokable]
        fn compute_prospective_edge_render_json(
            &self,
            graph_json: QString,
            nodes_json: QString,
            embeds_json: QString,
            from_path_json: QString,
            to_path_json: QString,
        ) -> QString;

        #[qinvokable]
        fn compute_prospective_edge_render(
            &self,
            graph_json: QString,
            nodes_json: QString,
            embeds_json: QString,
            from_path_json: QString,
            to_path_json: QString,
        ) -> QString;

        #[qinvokable]
        fn hit_test_edge_renders_json(
            &self,
            renders_json: QString,
            x: f64,
            y: f64,
            threshold: f64,
        ) -> QString;

        #[qinvokable]
        fn hit_test_edge_renders(
            &self,
            renders_json: QString,
            x: f64,
            y: f64,
            threshold: f64,
        ) -> QString;

        #[qinvokable]
        fn hit_test_nodes_json(&self, nodes_json: QString, x: f64, y: f64) -> QString;

        #[qinvokable]
        fn hit_test_nodes(&self, nodes_json: QString, x: f64, y: f64) -> QString;

        #[qinvokable]
        fn sync_starmap_scene(
            &self,
            scene_key: QString,
            graph_json: QString,
            nodes_json: QString,
            embeds_json: QString,
        ) -> QString;

        #[qinvokable]
        fn request_scene_move(
            self: Pin<&mut StarMapBackend>,
            scene_key: QString,
            request_id: u32,
            starmap_id: QString,
            kind: QString,
            visual_id: QString,
            patch_json: QString,
        ) -> bool;

        #[qinvokable]
        fn has_pending_scene_moves(&self) -> bool;

        #[qsignal]
        fn starmap_scene_move_finished(
            self: Pin<&mut StarMapBackend>,
            scene_key: QString,
            request_id: u32,
            result_json: QString,
            edges_json: QString,
        );

        #[qinvokable]
        fn compute_scene_edge_renders(
            &self,
            scene_key: QString,
            move_kind: QString,
            move_id: QString,
            move_x: f64,
            move_y: f64,
            has_override: bool,
        ) -> QString;

        #[qinvokable]
        fn compute_scene_prospective_edge_render(
            &self,
            scene_key: QString,
            from_path_json: QString,
            to_path_json: QString,
            reserved_id: QString,
        ) -> QString;

        #[qinvokable]
        fn hit_test_scene_node(&self, scene_key: QString, x: f64, y: f64) -> QString;

        #[qinvokable]
        fn hit_test_scene_edge(
            &self,
            scene_key: QString,
            x: f64,
            y: f64,
            threshold: f64,
        ) -> QString;

        #[qinvokable]
        fn hit_test_scene_edge_screen(
            &self,
            scene_key: QString,
            x: f64,
            y: f64,
            zoom: f64,
            pan_x: f64,
            pan_y: f64,
            threshold_px: f64,
        ) -> QString;

        #[qinvokable]
        fn release_scene_cache(&self, scene_key: QString) -> bool;

        #[qinvokable]
        fn create_scene_instance_id(&self) -> QString;

        #[qinvokable]
        fn add_starmap_link(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            link_json: QString,
        ) -> QString;

        #[qinvokable]
        fn update_starmap_link(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            link_id: QString,
            patch_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_starmap_link(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            link_id: QString,
            expected_revision: u64,
        ) -> QString;

        #[qinvokable]
        fn list_starmap_links(&self, starmap_id: QString) -> QString;

        #[qinvokable]
        fn record_interaction(
            &self,
            event: QString,
            scene_path_key: QString,
            starmap_id: QString,
            item_kind: QString,
            item_id: QString,
            fields_json: QString,
        );

        /// Issue #1032：子星图预览由后台共享服务构建，三个入口都在 QObject 侧
        /// 把后台事件排队回 Qt 线程再发信号。
        #[qinvokable]
        fn request_starmap_preview(
            self: Pin<&mut StarMapBackend>,
            request_id: u32,
            starmap_id: QString,
        );

        #[qinvokable]
        fn finalize_starmap_preview(
            self: Pin<&mut StarMapBackend>,
            request_id: u32,
            starmap_id: QString,
            graph_revision: QString,
            layouts_json: QString,
        );

        #[qinvokable]
        fn invalidate_starmap_preview(
            self: Pin<&mut StarMapBackend>,
            starmap_id: QString,
            revision: u64,
            event_key: QString,
        );

    }

    impl cxx_qt::Threading for StarMapBackend {}
}

/// QML 可见的星图后端在 Rust 侧的状态。
#[derive(Default)]
pub struct StarMapBackendRust {
    app: AppRef,
    // Issue #1029 评论：同一 Canvas 可能同时存在旧场景 / 活动场景两个
    // StarMapActiveScene，且同一张图可经不同 Embed 路径打开。显示缓存必须按
    // 场景实例 + starmapId + scenePathKey 隔离，不能由一个全局缓存互相覆盖，
    // 也不能让同图同路径的两个实例互相释放。
    scene_caches: std::cell::RefCell<
        std::collections::HashMap<String, crate::starmap_view::scene_cache::SceneCache>,
    >,
    next_scene_instance_id: std::cell::Cell<u64>,
    next_scene_generation: std::cell::Cell<u64>,
    pending_scene_moves: std::cell::RefCell<std::collections::HashSet<String>>,
}

/// 构造 QML 上下文属性用的后端实例，并注入 AppBackend 引用。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::StarMapBackend> {
    let mut backend = qobject::starmap_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

// 迁移前这个名字由 backend::app_backend 与 backend 模块重新导出，保留通路。
pub use qobject::StarMapBackend;

/// qmetaobject 的 QString → CXX-Qt 的 QString。
fn to_qstring(value: QString) -> qobject::QString {
    let text: String = value.into();
    text.into()
}

/// CXX-Qt 的 QString → qmetaobject 的 QString。
fn from_qstring(value: qobject::QString) -> QString {
    let text = String::from(&value);
    text.into()
}

impl StarMapBackendRust {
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

    fn list_starmaps_json(&self) -> QString {
        self.with_app(|app| app.list_starmaps_json())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn list_root_starmaps_json(&self) -> QString {
        self.with_app(|app| app.list_root_starmaps_json())
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn list_starmaps_for_project_json(&self, project_id: QString) -> QString {
        self.with_app(|app| app.list_starmaps_for_project_json(project_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn get_starmap_json(&self, starmap_id: QString) -> QString {
        self.with_app(|app| app.get_starmap_json(starmap_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn create_starmap_json(
        &mut self,
        title: QString,
        description: QString,
        accent_color: QString,
    ) -> QString {
        self.with_app_mut(|app| app.create_starmap_json(title, description, accent_color))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn rename_starmap_json(&mut self, starmap_id: QString, new_title: QString) -> QString {
        self.with_app_mut(|app| app.rename_starmap_json(starmap_id, new_title))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn delete_starmap_json(&mut self, starmap_id: QString) -> QString {
        self.with_app_mut(|app| app.delete_starmap_json(starmap_id))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn bind_starmap_to_project_json(
        &mut self,
        starmap_id: QString,
        project_id: QString,
    ) -> QString {
        self.with_app_mut(|app| app.bind_starmap_to_project_json(starmap_id, project_id))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn set_main_starmap_json(&mut self, starmap_id: QString, project_id: QString) -> QString {
        self.with_app_mut(|app| app.set_main_starmap_json(starmap_id, project_id))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn get_main_starmap_json(&self, project_id: QString) -> QString {
        self.with_app(|app| app.get_main_starmap_json(project_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn unbind_starmap_json(&mut self, starmap_id: QString) -> QString {
        self.with_app_mut(|app| app.unbind_starmap_json(starmap_id))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn list_starmap_library_json(&self, scope_json: QString) -> QString {
        self.with_app(|app| app.list_starmap_library_json(scope_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn show_starmap_library_asset_json(&mut self, target_json: QString) -> QString {
        self.with_app_mut(|app| app.show_starmap_library_asset_json(target_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }

    fn create_starmap_library_folder_json(
        &mut self,
        scope_json: QString,
        parent_folder_id: QString,
        name: QString,
    ) -> QString {
        self.with_app_mut(|app| {
            app.create_starmap_library_folder_json(scope_json, parent_folder_id, name)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn move_starmap_library_entry_json(
        &mut self,
        entry_id: QString,
        scope_json: QString,
        parent_folder_id: QString,
    ) -> QString {
        self.with_app_mut(|app| {
            app.move_starmap_library_entry_json(entry_id, scope_json, parent_folder_id)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn add_starmap_node_reference_json(
        &mut self,
        starmap_id: QString,
        asset_id: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| app.add_starmap_node_reference_json(starmap_id, asset_id, x, y))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn add_starmap_reference_json(
        &mut self,
        host_starmap_id: QString,
        target_starmap_id: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.add_starmap_reference_json(host_starmap_id, target_starmap_id, x, y)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn copy_starmap_library_asset_json(
        &mut self,
        target_json: QString,
        scope_json: QString,
        title: QString,
    ) -> QString {
        self.with_app_mut(|app| app.copy_starmap_library_asset_json(target_json, scope_json, title))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn list_starmap_asset_references_json(&self, target_json: QString) -> QString {
        self.with_app(|app| app.list_starmap_asset_references_json(target_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn delete_starmap_library_asset_json(&mut self, target_json: QString) -> QString {
        self.with_app_mut(|app| app.delete_starmap_library_asset_json(target_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn delete_starmap_node_assets_json(&mut self, asset_ids_json: QString) -> QString {
        self.with_app_mut(|app| app.delete_starmap_node_assets_json(asset_ids_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }

    fn release_starmap_library_asset_json(&mut self, target_json: QString) -> QString {
        self.with_app_mut(|app| app.release_starmap_library_asset_json(target_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }

    fn detach_starmap_node_instance_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
    ) -> QString {
        self.with_app_mut(|app| app.detach_starmap_node_instance_json(starmap_id, instance_id))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }

    fn remove_starmap_instance_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
        is_embed: bool,
    ) -> QString {
        self.with_app_mut(|app| app.remove_starmap_instance_json(starmap_id, instance_id, is_embed))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    /// QML 传来的 graph DTO JSON → Core StarMapGraph（边渲染入口共用）。
    fn core_graph_from_dto_json(
        graph_json: &str,
    ) -> Result<writer_core::starmap::types::StarMapGraph, String> {
        let graph_dto: writer_core::api::types::StarMapGraphDto =
            serde_json::from_str(graph_json).map_err(|e| format!("Invalid graph JSON: {}", e))?;
        <writer_core::starmap::types::StarMapGraph as std::convert::TryFrom<_>>::try_from(graph_dto)
            .map_err(|e| e.to_string())
    }

    fn compute_edge_renders_json(
        &self,
        graph_json: QString,
        nodes_json: QString,
        embeds_json: QString,
    ) -> QString {
        let graph = match Self::core_graph_from_dto_json(&graph_json.to_string()) {
            Ok(g) => g,
            Err(msg) => {
                return crate::backend::json_utils::envelope_error_json(
                    writer_core::api::WriterError::Other(msg),
                )
                .into()
            }
        };
        crate::starmap_view::bridge::compute_edge_renders_json(
            &graph,
            &nodes_json.to_string(),
            &embeds_json.to_string(),
        )
        .into()
    }
    fn compute_prospective_edge_render_json(
        &self,
        graph_json: QString,
        nodes_json: QString,
        embeds_json: QString,
        from_path_json: QString,
        to_path_json: QString,
    ) -> QString {
        let graph = match Self::core_graph_from_dto_json(&graph_json.to_string()) {
            Ok(g) => g,
            Err(msg) => {
                return crate::backend::json_utils::envelope_error_json(
                    writer_core::api::WriterError::Other(msg),
                )
                .into()
            }
        };
        crate::starmap_view::bridge::compute_prospective_edge_render_json(
            &graph,
            &nodes_json.to_string(),
            &embeds_json.to_string(),
            &from_path_json.to_string(),
            &to_path_json.to_string(),
        )
        .into()
    }
    fn hit_test_edge_renders_json(
        &self,
        renders_json: QString,
        x: f64,
        y: f64,
        threshold: f64,
    ) -> QString {
        let rj = renders_json.to_string();
        crate::starmap_view::bridge::hit_test_edge_renders_json(
            &rj,
            x as f32,
            y as f32,
            threshold as f32,
        )
        .into()
    }
    fn hit_test_nodes_json(&self, nodes_json: QString, x: f64, y: f64) -> QString {
        let nj = nodes_json.to_string();
        crate::starmap_view::bridge::hit_test_nodes_json(&nj, x as f32, y as f32).into()
    }
    fn bump_scene_generation(&self) -> u64 {
        let generation = self.next_scene_generation.get().wrapping_add(1);
        self.next_scene_generation.set(generation);
        generation
    }

    fn sync_starmap_scene(
        &self,
        scene_key: QString,
        graph_json: QString,
        nodes_json: QString,
        embeds_json: QString,
    ) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        let result = cache.sync(
            &graph_json.to_string(),
            &nodes_json.to_string(),
            &embeds_json.to_string(),
        );
        let raw = match result {
            Ok(()) => {
                cache.generation = self.bump_scene_generation();
                writer_core::api::ResultEnvelope::success(serde_json::json!({
                    "ready": true
                }))
                .to_json_string()
            }
            Err(msg) => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other(msg),
            ),
        };
        raw.into()
    }
    fn compute_scene_edge_renders(
        &self,
        scene_key: QString,
        move_kind: QString,
        move_id: QString,
        move_x: f64,
        move_y: f64,
        has_override: bool,
    ) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        if !cache.is_ready() {
            let raw = crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other(
                    "Star map scene cache is not initialized".to_string(),
                ),
            );
            return raw.into();
        }
        let move_override = if has_override {
            let id = move_id.to_string();
            match move_kind.to_string().as_str() {
                "node" => Some(crate::starmap_view::scene_cache::SceneMoveOverride::Node {
                    id,
                    x: move_x as f32,
                    y: move_y as f32,
                }),
                "embed" => Some(crate::starmap_view::scene_cache::SceneMoveOverride::Embed {
                    id,
                    x: move_x as f32,
                    y: move_y as f32,
                }),
                _ => None,
            }
        } else {
            None
        };
        let renders = cache.edge_renders(move_override.as_ref());
        let raw = writer_core::api::ResultEnvelope::success(renders).to_json_string();
        raw.into()
    }
    fn compute_scene_prospective_edge_render(
        &self,
        scene_key: QString,
        from_path_json: QString,
        to_path_json: QString,
        reserved_id: QString,
    ) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        let raw = match cache.prospective_edge_render(
            &from_path_json.to_string(),
            &to_path_json.to_string(),
            &reserved_id.to_string(),
        ) {
            Ok(render) => writer_core::api::ResultEnvelope::success(render).to_json_string(),
            Err(msg) => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other(msg),
            ),
        };
        raw.into()
    }
    fn hit_test_scene_node(&self, scene_key: QString, x: f64, y: f64) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        let raw = writer_core::api::ResultEnvelope::success(cache.hit_node(x as f32, y as f32))
            .to_json_string();
        raw.into()
    }
    fn hit_test_scene_edge(&self, scene_key: QString, x: f64, y: f64, threshold: f64) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        let raw = writer_core::api::ResultEnvelope::success(cache.hit_edge(
            x as f32,
            y as f32,
            threshold as f32,
        ))
        .to_json_string();
        raw.into()
    }
    fn hit_test_scene_edge_screen(
        &self,
        scene_key: QString,
        x: f64,
        y: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        threshold_px: f64,
    ) -> QString {
        let mut caches = self.scene_caches.borrow_mut();
        let cache = caches.entry(scene_key.to_string()).or_default();
        let raw = writer_core::api::ResultEnvelope::success(cache.hit_edge_screen(
            x,
            y,
            zoom,
            pan_x,
            pan_y,
            threshold_px,
        ))
        .to_json_string();
        raw.into()
    }
    fn release_scene_cache(&self, scene_key: QString) -> bool {
        // 只释放正在销毁的 StarMapActiveScene 对应缓存；另一个仍在过渡中的
        // 画布（同图不同 route 或旧层）保留自己的显示几何。
        self.scene_caches
            .borrow_mut()
            .remove(&scene_key.to_string())
            .is_some()
    }
    fn create_scene_instance_id(&self) -> QString {
        // 每个 StarMapGraphController / StarMapActiveScene 生命周期唯一；与图 ID、
        // 路径组合后即使同图同路径的两个实例也各自拥有独立显示缓存。
        let next = self.next_scene_instance_id.get().saturating_add(1);
        self.next_scene_instance_id.set(next);
        QString::from(format!("scene-{next}"))
    }
    fn get_starmap_graph_json(&self, starmap_id: QString) -> QString {
        self.with_app(|app| app.get_starmap_graph_json(starmap_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn workspace_changes_since_json(&self, offset: u64) -> QString {
        self.with_app(|app| app.workspace_changes_since_json(offset))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn resolve_starmap_path_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QString {
        self.with_app(|app| app.resolve_starmap_path_json(root_starmap_id, segments_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    // Issue #929：独立画布导航桥（Core 保存路由，平台只做投影与渲染）。
    fn resolve_starmap_navigation_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QString {
        self.with_app(|app| app.resolve_starmap_navigation_json(root_starmap_id, segments_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn enter_starmap_embed_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
        instance_id: QString,
    ) -> QString {
        self.with_app(|app| {
            app.enter_starmap_embed_json(root_starmap_id, segments_json, instance_id)
        })
        .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn exit_starmap_canvas_json(&self, route_json: QString) -> QString {
        self.with_app(|app| app.exit_starmap_canvas_json(route_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn plan_cross_layer_connection_json(
        &self,
        from_path_json: QString,
        to_path_json: QString,
    ) -> QString {
        self.with_app(|app| app.plan_cross_layer_connection_json(from_path_json, to_path_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn project_ancestor_starmap_edges(&self, root: QString, segments: QString) -> QString {
        self.with_app(|app| app.project_ancestor_starmap_edges(root, segments))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn note_starmap_operation(&self, starmap_id: QString) {
        let starmap_id = starmap_id.to_string();
        let _ = self.with_app(|app| app.note_human_starmap_operation(&starmap_id));
    }
    fn replay_starmap_proof_object(&self, request_json: QString) -> QString {
        self.with_app(|app| app.replay_starmap_proof_object_json(request_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn export_starmap_proof_object(&self, starmap_id: QString, device_id: QString) -> QString {
        self.with_app(|app| app.export_starmap_proof_object_json(starmap_id, device_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn create_starmap_node_json(
        &mut self,
        starmap_id: QString,
        title: QString,
        kind: QString,
        body: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| app.create_starmap_node_json(starmap_id, title, kind, body, x, y))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn update_starmap_node_json(
        &mut self,
        starmap_id: QString,
        node_id: QString,
        patch_json: QString,
    ) -> QString {
        self.with_app_mut(|app| app.update_starmap_node_json(starmap_id, node_id, patch_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn delete_starmap_node_json(
        &mut self,
        starmap_id: QString,
        node_id: QString,
        expected_revision: u64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.delete_starmap_node_json(starmap_id, node_id, expected_revision)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn create_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        from_node_id: QString,
        to_node_id: QString,
        kind: QString,
        label: QString,
    ) -> QString {
        self.with_app_mut(|app| {
            app.create_starmap_edge_json(starmap_id, from_node_id, to_node_id, kind, label)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn create_starmap_edge_with_paths_json(
        &mut self,
        starmap_id: QString,
        from_path_json: QString,
        to_path_json: QString,
        kind: QString,
        label: QString,
        reserved_id: QString,
    ) -> QString {
        self.with_app_mut(|app| {
            app.create_starmap_edge_with_paths_json(
                starmap_id,
                from_path_json,
                to_path_json,
                kind,
                label,
                reserved_id,
            )
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn update_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        edge_id: QString,
        patch_json: QString,
    ) -> QString {
        self.with_app_mut(|app| app.update_starmap_edge_json(starmap_id, edge_id, patch_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn delete_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        edge_id: QString,
        expected_revision: u64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.delete_starmap_edge_json(starmap_id, edge_id, expected_revision)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn create_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        target_starmap_id: QString,
        label: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.create_starmap_embed_json(starmap_id, target_starmap_id, label, x, y)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn embed_existing_starmap_json(
        &mut self,
        host_starmap_id: QString,
        child_starmap_id: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.embed_existing_starmap_json(host_starmap_id, child_starmap_id, x, y)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn create_starmap_child_embed_json(
        &mut self,
        host_starmap_id: QString,
        title: QString,
        x: f64,
        y: f64,
    ) -> QString {
        self.with_app_mut(|app| app.create_starmap_child_embed_json(host_starmap_id, title, x, y))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn update_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
        patch_json: QString,
    ) -> QString {
        self.with_app_mut(|app| app.update_starmap_embed_json(starmap_id, instance_id, patch_json))
            .unwrap_or_else(|_| {
                QString::from(crate::backend::json_utils::borrow_conflict_error_json())
            })
    }
    fn delete_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
        expected_revision: u64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.delete_starmap_embed_json(starmap_id, instance_id, expected_revision)
        })
        .unwrap_or_else(|_| QString::from(crate::backend::json_utils::borrow_conflict_error_json()))
    }
    fn add_starmap_link(&mut self, starmap_id: QString, link_json: QString) -> QString {
        self.with_app_mut(|app| app.add_starmap_link_json(starmap_id, link_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn update_starmap_link(
        &mut self,
        starmap_id: QString,
        link_id: QString,
        patch_json: QString,
    ) -> QString {
        self.with_app_mut(|app| app.update_starmap_link_json(starmap_id, link_id, patch_json))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn delete_starmap_link(
        &mut self,
        starmap_id: QString,
        link_id: QString,
        expected_revision: u64,
    ) -> QString {
        self.with_app_mut(|app| {
            app.delete_starmap_link_json(starmap_id, link_id, expected_revision)
        })
        .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }
    fn list_starmap_links(&self, starmap_id: QString) -> QString {
        self.with_app(|app| app.list_starmap_links_json(starmap_id))
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json().into())
    }

    /// Issue #814 评论 5935346839: QML 星图交互边界日志入口。
    ///
    /// QML 在手势边界（pointer_press / pan_begin / pan_end / move_begin /
    /// move_end / connect_begin / connect_end / selection_changed /
    /// context_menu_open / scene_resolved / scene_resolve_failed /
    /// embed_chrome_press / embed_child_scene_activated 等）调用此方法，
    /// 把结构化事件交给 `writer_diagnostics::record_event` 落盘。
    ///
    /// - `origin = User`：用户主动交互
    /// - `event` 统一加 `starmap.` 前缀
    /// - `target = linux_qt.starmap`
    /// - 不受 `WRITER_DEBUG_QML` 环境变量控制；writer_diagnostics 内部根据
    ///   enabled 配置决定是否落盘，用户在设置里开启"诊断日志"时正常落盘。
    /// - `fields_json` 解析失败或不是 Object 时插入 `fields_parse_error: true`，
    ///   解析失败不影响交互本身（不 panic、不返回错误）。
    fn record_interaction(
        &self,
        event: QString,
        scene_path_key: QString,
        starmap_id: QString,
        item_kind: QString,
        item_id: QString,
        fields_json: QString,
    ) {
        let event_name = format!("starmap.{event}");
        let mut fields: std::collections::BTreeMap<String, serde_json::Value> =
            std::collections::BTreeMap::new();
        fields.insert("scenePathKey".into(), scene_path_key.to_string().into());
        fields.insert("starmapId".into(), starmap_id.to_string().into());
        fields.insert("itemKind".into(), item_kind.to_string().into());
        fields.insert("itemId".into(), item_id.to_string().into());
        // 合并 QML 传入的自定义字段。解析失败或不是 JSON Object 时只记一个
        // 标记，不影响交互本身。
        let extra = fields_json.to_string();
        if !extra.is_empty() {
            match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&extra) {
                Ok(obj) => fields.extend(obj),
                Err(_) => {
                    fields.insert("fields_parse_error".into(), true.into());
                }
            }
        }
        writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sequence: 0,
            session_id: String::new(),
            level: writer_diagnostics::DiagnosticLevel::Info,
            origin: writer_diagnostics::DiagnosticOrigin::User,
            event: event_name,
            target: "linux_qt.starmap".to_string(),
            message: None,
            fields,
        });
    }
}

impl qobject::StarMapBackend {
    /// 预览任务失败统一出口。
    fn preview_failed(
        mut self: Pin<&mut Self>,
        request_id: u32,
        starmap_id: qobject::QString,
        message: &str,
    ) {
        self.as_mut()
            .starmap_preview_failed(request_id, starmap_id, message.into());
    }

    /// 后台预览事件排队回到 Qt 线程后，在这里发射对应信号。
    fn dispatch_preview_event(
        mut self: Pin<&mut Self>,
        event: crate::starmap_view::preview_cache::PreviewEvent,
    ) {
        use crate::starmap_view::preview_cache::PreviewEvent;
        match event {
            PreviewEvent::GraphReady {
                request_id,
                starmap_id,
                graph_revision,
                graph_json,
            } => {
                self.as_mut().starmap_preview_graph_ready(
                    request_id,
                    starmap_id.into(),
                    graph_revision.into(),
                    graph_json.into(),
                );
            }
            PreviewEvent::Ready {
                request_id,
                starmap_id,
                graph_revision,
                snapshot_json,
            } => {
                self.as_mut().starmap_preview_ready(
                    request_id,
                    starmap_id.into(),
                    graph_revision.into(),
                    snapshot_json.into(),
                );
            }
            PreviewEvent::Failed {
                request_id,
                starmap_id,
                message,
            } => {
                self.as_mut()
                    .starmap_preview_failed(request_id, starmap_id.into(), message.into());
            }
        }
    }

    /// Issue #1032：向后台共享预览服务请求目标图数据。
    fn request_starmap_preview(
        mut self: Pin<&mut Self>,
        request_id: u32,
        starmap_id: qobject::QString,
    ) {
        let target = from_qstring(starmap_id.clone()).to_string();
        let context = match self.rust().with_app(|app| app.starmap_preview_context()) {
            Ok(Some(context)) => context,
            Ok(None) => {
                self.as_mut()
                    .preview_failed(request_id, starmap_id, "工作区尚未打开");
                return;
            }
            Err(error) => {
                self.as_mut()
                    .preview_failed(request_id, starmap_id, &error.to_string());
                return;
            }
        };
        let (data_root, projects_root, layout) = context;
        let preview_context = crate::starmap_view::preview_cache::PreviewContext::new(
            &data_root,
            &projects_root,
            &layout,
        );
        let qt_thread = self.qt_thread();
        let callback = move |event: crate::starmap_view::preview_cache::PreviewEvent| {
            // QObject 已销毁时 queue() 返回错误，直接丢弃。
            // Issue #1072 评论 C9：QObject 已销毁时 queue() 返回 Err，记录后丢弃。
            if qt_thread
                .queue(move |obj| obj.dispatch_preview_event(event))
                .is_err()
            {
                log::debug!("starmap preview event dropped: QObject already destroyed");
            }
        };
        crate::starmap_view::preview_cache::service().request_graph(
            request_id,
            preview_context,
            target,
            Box::new(callback),
        );
    }

    /// QML 已完成目标图的真实文本排版测量；把布局交给后台服务算边和 bounds。
    fn finalize_starmap_preview(
        mut self: Pin<&mut Self>,
        request_id: u32,
        starmap_id: qobject::QString,
        graph_revision: qobject::QString,
        layouts_json: qobject::QString,
    ) {
        let target = from_qstring(starmap_id.clone()).to_string();
        let revision = from_qstring(graph_revision).to_string();
        let layouts = match serde_json::from_str::<
            Vec<crate::starmap_view::preview_cache::PreviewNodeLayout>,
        >(&from_qstring(layouts_json).to_string())
        {
            Ok(layouts) => layouts,
            Err(error) => {
                self.as_mut().preview_failed(
                    request_id,
                    starmap_id,
                    &format!("节点布局 JSON 无效: {error}"),
                );
                return;
            }
        };
        let context = match self.rust().with_app(|app| app.starmap_preview_context()) {
            Ok(Some(context)) => context,
            Ok(None) => {
                self.as_mut()
                    .preview_failed(request_id, starmap_id, "工作区尚未打开");
                return;
            }
            Err(error) => {
                self.as_mut()
                    .preview_failed(request_id, starmap_id, &error.to_string());
                return;
            }
        };
        let (data_root, projects_root, layout) = context;
        let preview_context = crate::starmap_view::preview_cache::PreviewContext::new(
            &data_root,
            &projects_root,
            &layout,
        );
        let qt_thread = self.qt_thread();
        let callback = move |event: crate::starmap_view::preview_cache::PreviewEvent| {
            // Issue #1072 评论 C9：QObject 已销毁时 queue() 返回 Err，记录后丢弃。
            if qt_thread
                .queue(move |obj| obj.dispatch_preview_event(event))
                .is_err()
            {
                log::debug!("starmap preview event dropped: QObject already destroyed");
            }
        };
        crate::starmap_view::preview_cache::service().finalize(
            request_id,
            preview_context,
            target,
            revision,
            layouts,
            Box::new(callback),
        );
    }

    /// 工作区事件按目标 starmapId 精确标脏。
    fn invalidate_starmap_preview(
        mut self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        revision: u64,
        event_key: qobject::QString,
    ) {
        let target = from_qstring(starmap_id.clone()).to_string();
        let mut invalidated = true;
        if let Ok(Some(context)) = self.rust().with_app(|app| app.starmap_preview_context()) {
            let (data_root, projects_root, layout) = context;
            let preview_context = crate::starmap_view::preview_cache::PreviewContext::new(
                &data_root,
                &projects_root,
                &layout,
            );
            invalidated = crate::starmap_view::preview_cache::service().invalidate(
                &preview_context,
                &target,
                revision,
                &from_qstring(event_key).to_string(),
            );
        }
        if invalidated {
            self.as_mut()
                .starmap_preview_invalidated(starmap_id, revision);
        }
    }

    fn list_starmaps_json(&self) -> qobject::QString {
        to_qstring(self.rust().list_starmaps_json())
    }

    fn list_starmaps(&self) -> qobject::QString {
        to_qstring(self.rust().list_starmaps_json())
    }

    fn list_root_starmaps_json(&self) -> qobject::QString {
        to_qstring(self.rust().list_root_starmaps_json())
    }

    fn list_root_starmaps(&self) -> qobject::QString {
        to_qstring(self.rust().list_root_starmaps_json())
    }

    fn starmap_child_ids_json(&self, starmap_id: qobject::QString) -> qobject::QString {
        let id = starmap_id.to_string();
        let raw = self
            .rust()
            .with_app(|app| match app.core_api() {
                Some(core) => match core.starmap_child_ids(&id) {
                    Ok(ids) => writer_core::api::ResultEnvelope::success(ids).to_json_string(),
                    Err(error) => crate::backend::json_utils::envelope_error_json(error),
                },
                None => crate::backend::json_utils::envelope_error_json(
                    writer_core::api::WriterError::Other("core api not available".to_string()),
                ),
            })
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json());
        to_qstring(raw.into())
    }

    fn starmap_cover_counts_json(&self, starmap_id: qobject::QString) -> qobject::QString {
        let id = starmap_id.to_string();
        let raw = self
            .rust()
            .with_app(|app| {
                app.core_api()
                    .map(|core| crate::starmap_bridge::starmap_cover_counts(&core, &id))
                    .unwrap_or_default()
            })
            .unwrap_or_else(|_| crate::backend::json_utils::borrow_conflict_error_json());
        to_qstring(raw.into())
    }

    fn list_starmaps_for_project_json(&self, project_id: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_starmaps_for_project_json(from_qstring(project_id)),
        )
    }

    fn get_starmap_json(&self, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().get_starmap_json(from_qstring(starmap_id)))
    }

    fn create_starmap_json(
        self: Pin<&mut Self>,
        title: qobject::QString,
        description: qobject::QString,
        accent_color: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_json(
            from_qstring(title),
            from_qstring(description),
            from_qstring(accent_color),
        ))
    }

    fn create_starmap(
        self: Pin<&mut Self>,
        title: qobject::QString,
        description: qobject::QString,
        accent_color: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_json(
            from_qstring(title),
            from_qstring(description),
            from_qstring(accent_color),
        ))
    }

    fn rename_starmap_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        new_title: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .rename_starmap_json(from_qstring(starmap_id), from_qstring(new_title)),
        )
    }

    fn delete_starmap_json(self: Pin<&mut Self>, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .delete_starmap_json(from_qstring(starmap_id)),
        )
    }

    fn delete_starmap(self: Pin<&mut Self>, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .delete_starmap_json(from_qstring(starmap_id)),
        )
    }

    fn bind_starmap_to_project_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        project_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .bind_starmap_to_project_json(from_qstring(starmap_id), from_qstring(project_id)),
        )
    }

    fn set_main_starmap_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        project_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .set_main_starmap_json(from_qstring(starmap_id), from_qstring(project_id)),
        )
    }

    fn get_main_starmap_json(&self, project_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().get_main_starmap_json(from_qstring(project_id)))
    }

    fn unbind_starmap_json(self: Pin<&mut Self>, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .unbind_starmap_json(from_qstring(starmap_id)),
        )
    }

    fn list_starmap_library_json(&self, scope_json: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_starmap_library_json(from_qstring(scope_json)),
        )
    }

    fn show_starmap_library_asset_json(
        self: Pin<&mut Self>,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .show_starmap_library_asset_json(from_qstring(target_json)),
        )
    }

    fn create_starmap_library_folder_json(
        self: Pin<&mut Self>,
        scope_json: qobject::QString,
        parent_folder_id: qobject::QString,
        name: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_library_folder_json(
            from_qstring(scope_json),
            from_qstring(parent_folder_id),
            from_qstring(name),
        ))
    }

    fn move_starmap_library_entry_json(
        self: Pin<&mut Self>,
        entry_id: qobject::QString,
        scope_json: qobject::QString,
        parent_folder_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().move_starmap_library_entry_json(
            from_qstring(entry_id),
            from_qstring(scope_json),
            from_qstring(parent_folder_id),
        ))
    }

    fn add_starmap_node_reference_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        asset_id: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().add_starmap_node_reference_json(
            from_qstring(starmap_id),
            from_qstring(asset_id),
            x,
            y,
        ))
    }

    fn add_starmap_reference_json(
        self: Pin<&mut Self>,
        host_starmap_id: qobject::QString,
        target_starmap_id: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().add_starmap_reference_json(
            from_qstring(host_starmap_id),
            from_qstring(target_starmap_id),
            x,
            y,
        ))
    }

    fn copy_starmap_library_asset_json(
        self: Pin<&mut Self>,
        target_json: qobject::QString,
        scope_json: qobject::QString,
        title: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().copy_starmap_library_asset_json(
            from_qstring(target_json),
            from_qstring(scope_json),
            from_qstring(title),
        ))
    }

    fn list_starmap_asset_references_json(
        &self,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_starmap_asset_references_json(from_qstring(target_json)),
        )
    }

    fn delete_starmap_library_asset_json(
        self: Pin<&mut Self>,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .delete_starmap_library_asset_json(from_qstring(target_json)),
        )
    }

    fn delete_starmap_node_assets_json(
        self: Pin<&mut Self>,
        asset_ids_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .delete_starmap_node_assets_json(from_qstring(asset_ids_json)),
        )
    }

    fn release_starmap_library_asset_json(
        self: Pin<&mut Self>,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .release_starmap_library_asset_json(from_qstring(target_json)),
        )
    }

    fn detach_starmap_node_instance_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut().detach_starmap_node_instance_json(
                from_qstring(starmap_id),
                from_qstring(instance_id),
            ),
        )
    }

    fn remove_starmap_instance_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
        is_embed: bool,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().remove_starmap_instance_json(
            from_qstring(starmap_id),
            from_qstring(instance_id),
            is_embed,
        ))
    }

    fn get_starmap_graph_json(&self, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().get_starmap_graph_json(from_qstring(starmap_id)))
    }

    fn workspace_changes_since_json(&self, offset: u64) -> qobject::QString {
        to_qstring(self.rust().workspace_changes_since_json(offset))
    }

    fn get_starmap_graph(&self, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().get_starmap_graph_json(from_qstring(starmap_id)))
    }

    fn resolve_starmap_path_json(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust().resolve_starmap_path_json(
                from_qstring(root_starmap_id),
                from_qstring(segments_json),
            ),
        )
    }

    fn resolve_starmap_path(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust().resolve_starmap_path_json(
                from_qstring(root_starmap_id),
                from_qstring(segments_json),
            ),
        )
    }

    fn resolve_starmap_navigation_json(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().resolve_starmap_navigation_json(
            from_qstring(root_starmap_id),
            from_qstring(segments_json),
        ))
    }

    fn resolve_starmap_navigation(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().resolve_starmap_navigation_json(
            from_qstring(root_starmap_id),
            from_qstring(segments_json),
        ))
    }

    fn enter_starmap_embed_json(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
        instance_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().enter_starmap_embed_json(
            from_qstring(root_starmap_id),
            from_qstring(segments_json),
            from_qstring(instance_id),
        ))
    }

    fn enter_starmap_embed(
        &self,
        root_starmap_id: qobject::QString,
        segments_json: qobject::QString,
        instance_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().enter_starmap_embed_json(
            from_qstring(root_starmap_id),
            from_qstring(segments_json),
            from_qstring(instance_id),
        ))
    }

    fn exit_starmap_canvas_json(&self, route_json: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .exit_starmap_canvas_json(from_qstring(route_json)),
        )
    }

    fn exit_starmap_canvas(&self, route_json: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .exit_starmap_canvas_json(from_qstring(route_json)),
        )
    }

    fn plan_cross_layer_connection_json(
        &self,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().plan_cross_layer_connection_json(
            from_qstring(from_path_json),
            from_qstring(to_path_json),
        ))
    }

    fn plan_cross_layer_connection(
        &self,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().plan_cross_layer_connection_json(
            from_qstring(from_path_json),
            from_qstring(to_path_json),
        ))
    }

    fn project_ancestor_starmap_edges(
        &self,
        root: qobject::QString,
        segments: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .project_ancestor_starmap_edges(from_qstring(root), from_qstring(segments)),
        )
    }

    fn note_starmap_operation(&self, starmap_id: qobject::QString) {
        self.rust().note_starmap_operation(from_qstring(starmap_id));
    }

    fn replay_starmap_proof_object(&self, request_json: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .replay_starmap_proof_object(from_qstring(request_json)),
        )
    }

    fn export_starmap_proof_object(
        &self,
        starmap_id: qobject::QString,
        device_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .export_starmap_proof_object(from_qstring(starmap_id), from_qstring(device_id)),
        )
    }

    fn create_starmap_node_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        title: qobject::QString,
        kind: qobject::QString,
        body: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(title),
            from_qstring(kind),
            from_qstring(body),
            x,
            y,
        ))
    }

    fn create_starmap_node(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        title: qobject::QString,
        kind: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(title),
            from_qstring(kind),
            QString::default(),
            x,
            y,
        ))
    }

    fn update_starmap_node_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        node_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(node_id),
            from_qstring(patch_json),
        ))
    }

    fn update_starmap_node(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        node_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(node_id),
            from_qstring(patch_json),
        ))
    }

    fn delete_starmap_node_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        node_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(node_id),
            expected_revision,
        ))
    }

    fn delete_starmap_node(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        node_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_node_json(
            from_qstring(starmap_id),
            from_qstring(node_id),
            expected_revision,
        ))
    }

    fn create_starmap_edge_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        from_node_id: qobject::QString,
        to_node_id: qobject::QString,
        kind: qobject::QString,
        label: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(from_node_id),
            from_qstring(to_node_id),
            from_qstring(kind),
            from_qstring(label),
        ))
    }

    fn create_starmap_edge(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        from_node_id: qobject::QString,
        to_node_id: qobject::QString,
        kind: qobject::QString,
        label: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(from_node_id),
            from_qstring(to_node_id),
            from_qstring(kind),
            from_qstring(label),
        ))
    }

    fn create_starmap_edge_with_paths_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
        kind: qobject::QString,
        label: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_edge_with_paths_json(
            from_qstring(starmap_id),
            from_qstring(from_path_json),
            from_qstring(to_path_json),
            from_qstring(kind),
            from_qstring(label),
            QString::from(""),
        ))
    }

    fn create_starmap_edge_with_paths(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
        kind: qobject::QString,
        label: qobject::QString,
        reserved_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_edge_with_paths_json(
            from_qstring(starmap_id),
            from_qstring(from_path_json),
            from_qstring(to_path_json),
            from_qstring(kind),
            from_qstring(label),
            from_qstring(reserved_id),
        ))
    }

    fn reserve_starmap_edge_id(&self) -> qobject::QString {
        to_qstring(QString::from(format!("e_{}", uuid::Uuid::new_v4())))
    }

    fn route_starmap_overview_edges(&self, input: qobject::QString) -> qobject::QString {
        use writer_core::starmap::edge_routing::{self, RouteInput};
        let result = match serde_json::from_str::<RouteInput>(&from_qstring(input).to_string()) {
            Ok(input) => writer_core::api::ResultEnvelope::success(edge_routing::route(&input))
                .to_json_string(),
            Err(error) => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other(format!(
                    "Invalid overview route input: {error}"
                )),
            ),
        };
        to_qstring(QString::from(result))
    }

    fn update_starmap_edge_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        edge_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(edge_id),
            from_qstring(patch_json),
        ))
    }

    fn update_starmap_edge(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        edge_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(edge_id),
            from_qstring(patch_json),
        ))
    }

    fn delete_starmap_edge_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        edge_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(edge_id),
            expected_revision,
        ))
    }

    fn delete_starmap_edge(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        edge_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_edge_json(
            from_qstring(starmap_id),
            from_qstring(edge_id),
            expected_revision,
        ))
    }

    fn create_starmap_embed_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        target_starmap_id: qobject::QString,
        label: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(target_starmap_id),
            from_qstring(label),
            x,
            y,
        ))
    }

    fn create_starmap_embed(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        target_starmap_id: qobject::QString,
        label: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(target_starmap_id),
            from_qstring(label),
            x,
            y,
        ))
    }

    fn embed_existing_starmap_json(
        self: Pin<&mut Self>,
        host_starmap_id: qobject::QString,
        child_starmap_id: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().embed_existing_starmap_json(
            from_qstring(host_starmap_id),
            from_qstring(child_starmap_id),
            x,
            y,
        ))
    }

    fn embed_existing_starmap(
        self: Pin<&mut Self>,
        host_starmap_id: qobject::QString,
        child_starmap_id: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().embed_existing_starmap_json(
            from_qstring(host_starmap_id),
            from_qstring(child_starmap_id),
            x,
            y,
        ))
    }

    fn create_starmap_child_embed_json(
        self: Pin<&mut Self>,
        host_starmap_id: qobject::QString,
        title: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_child_embed_json(
            from_qstring(host_starmap_id),
            from_qstring(title),
            x,
            y,
        ))
    }

    fn create_starmap_child_embed(
        self: Pin<&mut Self>,
        host_starmap_id: qobject::QString,
        title: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().create_starmap_child_embed_json(
            from_qstring(host_starmap_id),
            from_qstring(title),
            x,
            y,
        ))
    }

    fn update_starmap_embed_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(instance_id),
            from_qstring(patch_json),
        ))
    }

    fn update_starmap_embed(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(instance_id),
            from_qstring(patch_json),
        ))
    }

    fn delete_starmap_embed_json(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(instance_id),
            expected_revision,
        ))
    }

    fn delete_starmap_embed(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        instance_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_embed_json(
            from_qstring(starmap_id),
            from_qstring(instance_id),
            expected_revision,
        ))
    }

    fn compute_edge_renders_json(
        &self,
        graph_json: qobject::QString,
        nodes_json: qobject::QString,
        embeds_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_edge_renders_json(
            from_qstring(graph_json),
            from_qstring(nodes_json),
            from_qstring(embeds_json),
        ))
    }

    fn compute_edge_renders(
        &self,
        graph_json: qobject::QString,
        nodes_json: qobject::QString,
        embeds_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_edge_renders_json(
            from_qstring(graph_json),
            from_qstring(nodes_json),
            from_qstring(embeds_json),
        ))
    }

    fn compute_prospective_edge_render_json(
        &self,
        graph_json: qobject::QString,
        nodes_json: qobject::QString,
        embeds_json: qobject::QString,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_prospective_edge_render_json(
            from_qstring(graph_json),
            from_qstring(nodes_json),
            from_qstring(embeds_json),
            from_qstring(from_path_json),
            from_qstring(to_path_json),
        ))
    }

    fn compute_prospective_edge_render(
        &self,
        graph_json: qobject::QString,
        nodes_json: qobject::QString,
        embeds_json: qobject::QString,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_prospective_edge_render_json(
            from_qstring(graph_json),
            from_qstring(nodes_json),
            from_qstring(embeds_json),
            from_qstring(from_path_json),
            from_qstring(to_path_json),
        ))
    }

    fn hit_test_edge_renders_json(
        &self,
        renders_json: qobject::QString,
        x: f64,
        y: f64,
        threshold: f64,
    ) -> qobject::QString {
        to_qstring(self.rust().hit_test_edge_renders_json(
            from_qstring(renders_json),
            x,
            y,
            threshold,
        ))
    }

    fn hit_test_edge_renders(
        &self,
        renders_json: qobject::QString,
        x: f64,
        y: f64,
        threshold: f64,
    ) -> qobject::QString {
        to_qstring(self.rust().hit_test_edge_renders_json(
            from_qstring(renders_json),
            x,
            y,
            threshold,
        ))
    }

    fn hit_test_nodes_json(
        &self,
        nodes_json: qobject::QString,
        x: f64,
        y: f64,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .hit_test_nodes_json(from_qstring(nodes_json), x, y),
        )
    }

    fn hit_test_nodes(&self, nodes_json: qobject::QString, x: f64, y: f64) -> qobject::QString {
        to_qstring(
            self.rust()
                .hit_test_nodes_json(from_qstring(nodes_json), x, y),
        )
    }

    fn sync_starmap_scene(
        &self,
        scene_key: qobject::QString,
        graph_json: qobject::QString,
        nodes_json: qobject::QString,
        embeds_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().sync_starmap_scene(
            from_qstring(scene_key),
            from_qstring(graph_json),
            from_qstring(nodes_json),
            from_qstring(embeds_json),
        ))
    }

    fn compute_scene_edge_renders(
        &self,
        scene_key: qobject::QString,
        move_kind: qobject::QString,
        move_id: qobject::QString,
        move_x: f64,
        move_y: f64,
        has_override: bool,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_scene_edge_renders(
            from_qstring(scene_key),
            from_qstring(move_kind),
            from_qstring(move_id),
            move_x,
            move_y,
            has_override,
        ))
    }

    fn compute_scene_prospective_edge_render(
        &self,
        scene_key: qobject::QString,
        from_path_json: qobject::QString,
        to_path_json: qobject::QString,
        reserved_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().compute_scene_prospective_edge_render(
            from_qstring(scene_key),
            from_qstring(from_path_json),
            from_qstring(to_path_json),
            from_qstring(reserved_id),
        ))
    }

    fn hit_test_scene_node(&self, scene_key: qobject::QString, x: f64, y: f64) -> qobject::QString {
        to_qstring(
            self.rust()
                .hit_test_scene_node(from_qstring(scene_key), x, y),
        )
    }

    fn hit_test_scene_edge(
        &self,
        scene_key: qobject::QString,
        x: f64,
        y: f64,
        threshold: f64,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .hit_test_scene_edge(from_qstring(scene_key), x, y, threshold),
        )
    }

    fn hit_test_scene_edge_screen(
        &self,
        scene_key: qobject::QString,
        x: f64,
        y: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        threshold_px: f64,
    ) -> qobject::QString {
        to_qstring(self.rust().hit_test_scene_edge_screen(
            from_qstring(scene_key),
            x,
            y,
            zoom,
            pan_x,
            pan_y,
            threshold_px,
        ))
    }

    fn release_scene_cache(&self, scene_key: qobject::QString) -> bool {
        self.rust().release_scene_cache(from_qstring(scene_key))
    }

    fn create_scene_instance_id(&self) -> qobject::QString {
        to_qstring(self.rust().create_scene_instance_id())
    }

    fn add_starmap_link(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        link_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust_mut()
                .add_starmap_link(from_qstring(starmap_id), from_qstring(link_json)),
        )
    }

    fn update_starmap_link(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        link_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().update_starmap_link(
            from_qstring(starmap_id),
            from_qstring(link_id),
            from_qstring(patch_json),
        ))
    }

    fn delete_starmap_link(
        self: Pin<&mut Self>,
        starmap_id: qobject::QString,
        link_id: qobject::QString,
        expected_revision: u64,
    ) -> qobject::QString {
        to_qstring(self.rust_mut().delete_starmap_link(
            from_qstring(starmap_id),
            from_qstring(link_id),
            expected_revision,
        ))
    }

    fn list_starmap_links(&self, starmap_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().list_starmap_links(from_qstring(starmap_id)))
    }

    fn record_interaction(
        &self,
        event: qobject::QString,
        scene_path_key: qobject::QString,
        starmap_id: qobject::QString,
        item_kind: qobject::QString,
        item_id: qobject::QString,
        fields_json: qobject::QString,
    ) {
        self.rust().record_interaction(
            from_qstring(event),
            from_qstring(scene_path_key),
            from_qstring(starmap_id),
            from_qstring(item_kind),
            from_qstring(item_id),
            from_qstring(fields_json),
        );
    }
}

// 原本内联在 `impl AppBackend`（定义在 app_backend.rs）里的星图领域方法，
// 按关注点拆成三个子模块：
//   - documents.rs：星图本体 CRUD + 作品绑定 / 主星图
//   - graph.rs：graph 读取、节点与边增删改、坐标布局落盘
//   - links.rs：内部跳转链接增删改查
// 本文件保留 QObject 桥接层（`StarMapBackend` 的 qt_method 实现）与共享的
// with_app / with_app_mut / log_starmap_envelope / record_interaction 工具方法。
// 本模块在 app_backend.rs 里是用 `#[path = "starmap_backend.rs"]` 声明的，
// 这种声明下子模块默认被解析到 backend/ 同级目录，所以这里必须显式写 #[path]。
#[path = "starmap_backend/documents.rs"]
mod documents;
#[path = "starmap_backend/graph.rs"]
mod graph;
#[path = "starmap_backend/links.rs"]
mod links;

#[path = "starmap_backend/move_jobs.rs"]
mod move_jobs;
