#![allow(clippy::doc_lazy_continuation)]
//! 写作区右栏内嵌星图的退出入口。
//!
//! 这些是源码级契约测试：QML 需要完整 Kirigami/Quick 运行环境，CI 的 Linux Qt
//! 单元测试通过静态断言保证内嵌星图时面板头部保留两级退出入口：
//! 1. 根画布退回右栏的星图列表，子画布返回父星图（面板内导航）；
//! 2. 显式退出写作区进入完整星图页面（route=starmap），且切 route 前必须
//!    先提交星图节点编辑并走正文保存屏障。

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
fn right_drawer_header_exposes_embedded_starmap_exit_entries() {
    let src = read_src("qml/RightDrawer.qml");

    let back = slice_between(&src, "id: embeddedStarmapBackButton", "Label {");
    assert!(
        back.contains("visible: root.selectedTool === \"starmap\"")
            && back.contains("root.embeddedStarmapId !== \"\""),
        "返回入口只在右栏星图内嵌态出现：\n{back}"
    );
    assert!(
        back.contains("qsTr(\"返回星图列表\")") && back.contains("qsTr(\"返回父星图\")"),
        "面板内返回要区分根画布退回星图列表与子画布返回父星图：\n{back}"
    );
    assert!(
        back.contains("onClicked: root.leaveEmbeddedStarmap()"),
        "点击必须走统一的内嵌星图返回函数：\n{back}"
    );

    let exit = slice_between(&src, "id: exitStarmapPageButton", "// Close button");
    assert!(
        exit.contains("visible: root.selectedTool === \"starmap\"")
            && exit.contains("root.embeddedStarmapId !== \"\""),
        "退出到星图页面入口只在右栏星图内嵌态出现：\n{exit}"
    );
    assert!(
        exit.contains("qsTr(\"退出到星图页面\")"),
        "入口文案必须明确是退出到星图页面：\n{exit}"
    );
    assert!(
        exit.contains("onClicked: root.requestExitToStarmapPage()"),
        "点击必须走统一的显式退出函数：\n{exit}"
    );
}

#[test]
fn right_drawer_leave_embedded_starmap_uses_workspace_navigation() {
    let src = read_src("qml/RightDrawer.qml");
    let leave = slice_between(
        &src,
        "function leaveEmbeddedStarmap()",
        "function flushEmbeddedStarmapEdit()",
    );
    assert!(
        leave.contains("embeddedStarmapWorkspace.navigateBack()"),
        "面板内返回必须复用 StarMapWorkspace.navigateBack 的层级导航与草稿提交：\n{leave}"
    );

    let workspace = read_src("qml/StarMapWorkspace.qml");
    let navigate_back = slice_between(
        &workspace,
        "function navigateBack()",
        "// 根图已经可见时保留当前镜头",
    );
    assert!(
        navigate_back.contains("root.backClicked()"),
        "根画布退出必须发出 backClicked，交给右栏清空嵌入状态：\n{navigate_back}"
    );
    assert!(
        navigate_back.contains("canvas.focusParentScene()"),
        "子画布必须先沿 Core 路由返回父星图：\n{navigate_back}"
    );

    let embed_state = slice_between(
        &src,
        "StarMapWorkspace {",
        "// 统计 — 复用现有 StatsPreviewPage",
    );
    assert!(
        embed_state.contains("onBackClicked: {")
            && embed_state.contains("root.embeddedStarmapId = \"\"")
            && embed_state.contains("root.embeddedStarmapTitle = \"\""),
        "根画布退出后要退回右栏星图列表：\n{embed_state}"
    );
}

#[test]
fn exit_to_starmap_page_flushes_embedded_edit_and_emits_request() {
    let src = read_src("qml/RightDrawer.qml");
    let flush = slice_between(
        &src,
        "function flushEmbeddedStarmapEdit()",
        "function requestExitToStarmapPage()",
    );
    assert!(
        flush.contains("embeddedStarmapWorkspace.flushPendingNodeEdit()"),
        "退出前必须提交内嵌星图节点编辑，失败保留草稿：\n{flush}"
    );

    let request = slice_between(
        &src,
        "function requestExitToStarmapPage()",
        "signal closeRequested()",
    );
    assert!(
        request.contains("root.flushEmbeddedStarmapEdit()"),
        "退出前必须先检查节点编辑提交：\n{request}"
    );
    assert!(
        request.contains(
            "root.exitToStarmapPageRequested(root.embeddedStarmapId, root.embeddedStarmapTitle)"
        ),
        "节点编辑提交成功后发出完整星图页面请求：\n{request}"
    );
    assert!(
        src.contains("signal exitToStarmapPageRequested(string starmapId, string title)"),
        "RightDrawer 必须暴露显式退出请求信号"
    );
}

#[test]
fn writing_workspace_forwards_exit_request_and_shell_saves_before_route_switch() {
    let workspace = read_src("qml/WritingWorkspace.qml");
    assert!(
        workspace.contains("signal exitToStarmapPageRequested(string starmapId, string title)"),
        "WritingWorkspace 必须向上转发退出到星图页面的请求"
    );
    let drawer = slice_between(
        &workspace,
        "RightDrawer {",
        "// Issue #825：最右竖向工具 rail",
    );
    assert!(
        drawer.contains("onExitToStarmapPageRequested: function(starmapId, title)")
            && drawer.contains("root.exitToStarmapPageRequested(starmapId, title)"),
        "RightDrawer 的显式退出请求必须由 WritingWorkspace 转发：\n{drawer}"
    );
    assert!(
        workspace.contains("function flushEmbeddedStarmapEdit()"),
        "WritingWorkspace 必须向壳层暴露内嵌星图节点编辑提交入口"
    );

    let main = read_src("qml/main.qml");
    let search_nav = read_src("qml/SearchNavigationController.qml");
    let exit_fn = slice_between(
        &search_nav,
        "function exitWritingToStarmapPage(starmapId, title)",
        "function revealAnnotationMapObject",
    );
    assert!(
        exit_fn.contains("windowRef.preSyncBarrier(function(saved)"),
        "退出到星图页面必须先走正文保存屏障：\n{exit_fn}"
    );
    assert!(
        exit_fn.contains("windowRef.showPassiveNotification("),
        "保存未完成时必须提示并留在写作区：\n{exit_fn}"
    );
    assert!(
        exit_fn.contains("writing.flushEmbeddedStarmapEdit()"),
        "切 route 前必须再确认内嵌星图节点编辑已提交：\n{exit_fn}"
    );
    assert!(
        exit_fn.contains("appControllerRef.openRootStarmap(id, title)"),
        "保存屏障通过后才切换 route 进入完整星图页面：\n{exit_fn}"
    );

    let instance = slice_between(
        &main,
        "id: writingWorkspaceLoader",
        "// EmptyWorkspace: loaded only when no workspace",
    );
    assert!(
        instance.contains("onExitToStarmapPageRequested: function(starmapId, title)")
            && instance.contains("window.exitWritingToStarmapPage(starmapId, title)"),
        "main.qml 的 WritingWorkspace 实例必须接入显式退出请求：\n{instance}"
    );
    assert!(
        !instance.contains("openRootStarmap") && !instance.contains("onOpenStarmapWorkspace"),
        "列表点击仍走内嵌，壳层只在显式退出函数里切 route：\n{instance}"
    );
}
