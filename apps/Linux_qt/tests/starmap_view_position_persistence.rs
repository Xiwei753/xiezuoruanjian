#![allow(clippy::doc_lazy_continuation)]
//! 每部作品记住内嵌星图的上次查看位置（根星图 + 子图路径 + 镜头）。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

fn linux_qt_root() -> PathBuf {
    PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
}

fn read_src(rel: &str) -> String {
    let path = linux_qt_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

fn slice_between(src: &str, start_marker: &str, end_marker: &str) -> String {
    let start = src
        .find(start_marker)
        .unwrap_or_else(|| panic!("start marker `{start_marker}` must exist"));
    let rest = &src[start..];
    let end = rest
        .find(end_marker)
        .unwrap_or_else(|| panic!("end marker `{end_marker}` must exist after `{start_marker}`"));
    rest[..end].to_string()
}

#[test]
fn core_and_workspace_backend_expose_per_project_starmap_view() {
    let core = read_src("../../core/writer_core/src/app_config.rs");
    assert!(
        core.contains("pub struct StarmapViewState")
            && core.contains("pub starmap_view_by_project: HashMap<String, StarmapViewState>")
            && core.contains("pub fn save_project_starmap_view(")
            && core.contains("pub fn get_project_starmap_view(")
            && core.contains("pub fn clear_project_starmap_view("),
        "Core 必须按作品保存/读取/清除星图查看位置"
    );
    let backend = read_src("src/backend/workspace_backend.rs");
    assert!(
        backend.contains("fn save_project_starmap_view(")
            && backend.contains("fn get_project_starmap_view(")
            && backend.contains("fn clear_project_starmap_view("),
        "WorkspaceBackend 必须把浏览位置持久化接口暴露给 QML"
    );
}

#[test]
fn writing_workspace_passes_backend_and_right_drawer_restores_by_project() {
    let writing = read_src("qml/WritingWorkspace.qml");
    assert!(
        writing.contains("workspaceBackendRef: root.workspaceBackendRef"),
        "写作页必须把共享持久化后端透传给右栏星图区"
    );
    let drawer = read_src("qml/RightDrawer.qml");
    assert!(
        drawer.contains("property var workspaceBackendRef: null")
            && drawer.contains("root.workspaceBackendRef.get_project_starmap_view(")
            && drawer.contains("root.workspaceBackendRef.save_project_starmap_view(")
            && drawer.contains("root.workspaceBackendRef.clear_project_starmap_view("),
        "右栏必须按作品恢复、保存并在显式返回列表时清除星图位置"
    );
    assert!(
        drawer.contains("function restoreEmbeddedStarmapView()")
            && drawer.contains("function scheduleEmbeddedViewSave()")
            && drawer.contains("function commitPendingEmbeddedViewSave()")
            && drawer.contains("onWorkspaceProjectIdChanged:")
            && drawer.contains("onViewStateChanged: root.scheduleEmbeddedViewSave()"),
        "切换作品/镜头或打开星图时都要恢复或保存本作品的位置"
    );
    assert!(
        drawer.contains("root.clearStoredEmbeddedView(root._embeddedStarmapProjectId")
            && drawer.contains("root.embeddedStarmapId = \"\""),
        "显式返回星图列表后不得立刻重新恢复旧星图"
    );
}

#[test]
fn canvas_and_workspace_snapshot_and_restore_route_and_camera() {
    let canvas = read_src("qml/StarMapCanvas.qml");
    assert!(
        canvas.contains("signal viewStateChanged()")
            && canvas.contains("function viewStateSnapshot()")
            && canvas.contains("function restoreCameraState(cam)")
            && canvas.contains("rootStarmapId: String(currentRoute.rootStarmapId || starmapId || \"\")")
            && canvas.contains("routeSegmentsJson: segmentsJsonOf(currentRoute)"),
        "画布必须导出当前路由与镜头并支持恢复镜头"
    );
    let workspace = read_src("qml/StarMapWorkspace.qml");
    assert!(
        workspace.contains("signal viewStateChanged()")
            && workspace.contains("function currentStarmapViewState()")
            && workspace.contains("function restoreStarmapView(view)")
            && workspace.contains("canvas.navigateToTreeRoute(targetRoot, segmentsJson, \"\")")
            && workspace.contains("onViewStateChanged: root.viewStateChanged()"),
        "星图工作区必须转发查看位置变化并恢复根图、子图路径与镜头"
    );
    assert!(
        workspace.contains("if (!canvas.navigateToTreeRoute(targetRoot, \"[]\", \"\"))"),
        "记录的子图路径失效时必须退回根星图而不是留下空白"
    );
}
