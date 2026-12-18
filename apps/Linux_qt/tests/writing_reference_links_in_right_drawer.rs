#![allow(clippy::doc_lazy_continuation)]
//! 正文引用关系改在右栏星图区静态高亮，不再在正文上覆盖浮动面板。
//!
//! 这些是源码级契约测试：QML 需要完整 Kirigami/Quick 运行环境，CI 的
//! Linux Qt 单元测试通过静态断言保证各 QML 组件之间的注入链没有被断开。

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
fn writing_workspace_keeps_reference_query_hidden_and_forwards_neighbors() {
    let src = read_src("qml/WritingWorkspace.qml");
    assert!(
        !src.contains("referenceOverlay"),
        "WritingWorkspace 不得再实例化可见的引用关系浮层"
    );
    let query = slice_between(&src, "ReferenceOverlay {", "}");
    assert!(
        query.contains("visible: false") && query.contains("drawingAllowed: false"),
        "正文页的引用查询只保留数据，不再绘制浮层：\n{query}"
    );
    let drawer = slice_between(&src, "RightDrawer {", "// Issue #825：最右竖向工具 rail");
    assert!(
        drawer.contains("referenceNeighbors: root.referenceNeighborRefs"),
        "写作区必须把引用对端传给右栏星图区：\n{drawer}"
    );
}

#[test]
fn right_drawer_passes_reference_neighbors_and_reveals_embedded_target() {
    let src = read_src("qml/RightDrawer.qml");
    assert!(
        src.contains("property var referenceNeighbors: []"),
        "RightDrawer 必须接收写作区引用对端"
    );
    assert!(
        src.contains("function applyPendingEmbeddedReferenceTarget()"),
        "RightDrawer 必须等内嵌星图画布就绪后应用引用定位目标"
    );
    let list_state = slice_between(&src, "StarMapPage {", "onReferenceTargetRequested");
    assert!(
        list_state.contains("referenceNeighbors: root.referenceNeighbors"),
        "右栏星图列表必须接收引用对端做静态高亮：\n{list_state}"
    );
    assert!(
        list_state.contains("embeddedStarmapList.referenceTargetForStarmap(starmapId)"),
        "点开被引用的星图必须把目标节点/子图交给内嵌画布：\n{list_state}"
    );
    let embed_state = slice_between(&src, "StarMapWorkspace {", "// 统计 — 复用现有 StatsPreviewPage");
    assert!(
        embed_state.contains("externalReferenceNeighbors: root.referenceNeighbors"),
        "内嵌星图工作区必须拿到引用对端做静态描边：\n{embed_state}"
    );
    assert!(
        src.contains("embeddedStarmapWorkspace.revealLibraryReference"),
        "内嵌星图必须通过工作区定位引用目标"
    );
    assert!(
        embed_state.contains("onSceneGeometryReady"),
        "引用目标应等画布几何就绪后再定位：\n{embed_state}"
    );
}

#[test]
fn starmap_page_resolves_node_asset_and_instance_references() {
    let src = read_src("qml/StarMapPage.qml");
    assert!(
        src.contains("property var referenceNeighbors: []"),
        "StarMapPage 必须接收右栏引用对端"
    );
    assert!(
        src.contains("function referenceResolutionsFor(ref)"),
        "StarMapPage 必须把注解引用解析成所属星图加画布目标"
    );
    assert!(
        src.contains("list_starmap_asset_references_json"),
        "共享节点素材引用必须通过库索引展开到实例所在星图"
    );
    assert!(
        src.contains("function referenceTargetForStarmap(starmapId)"),
        "点开被引用的星图时必须能取到节点/子图定位目标"
    );
    let neighbors = slice_between(
        &src,
        "readonly property var referenceNeighborRefs: {",
        "readonly property var referenceAnchorRect",
    );
    assert!(
        neighbors.contains("root.assetReferences(String(ref2.objectId || \"\"))"),
        "节点素材引用必须展开为星图列表可识别的实例引用：\n{neighbors}"
    );
}

#[test]
fn hub_cover_shelf_highlights_starmap_containing_node_reference() {
    let src = read_src("qml/HubCoverShelf.qml");
    let highlight = slice_between(&src, "function isReferenceHighlighted(kind, id) {", "function selectedAnchorRect()");
    assert!(
        highlight.contains("ref.kind === \"nodeInstance\"")
            && highlight.contains("ref.kind === \"embedInstance\"")
            && highlight.contains("String(ref.starmapId || \"\") === String(id)"),
        "星图封面高亮必须支持节点/子图实例引用按所属星图命中：\n{highlight}"
    );
}

#[test]
fn starmap_workspace_merges_external_reference_highlight_without_new_animation() {
    let src = read_src("qml/StarMapWorkspace.qml");
    assert!(
        src.contains("property var externalReferenceNeighbors: []"),
        "内嵌星图工作区必须接收外部引用对端"
    );
    assert!(
        src.contains("function revealLibraryReference(ownerStarmapId, target)"),
        "星图工作区必须转发引用目标定位到内嵌画布"
    );
    let refs = slice_between(
        &src,
        "readonly property var referenceNeighborRefs: {",
        "// Issue #984",
    );
    assert!(
        refs.contains("root.externalReferenceNeighbors"),
        "星图画布引用描边必须合并写作区引用对端：\n{refs}"
    );
}

#[test]
fn starmap_active_scene_highlights_reference_with_distinct_color_and_shape() {
    let src = read_src("qml/StarMapActiveScene.qml");
    assert!(
        src.contains("readonly property color _referenceHighlightColor: dt.tertiary"),
        "自动引用高亮必须使用与手动选中强调色不同的语义色"
    );
    let highlight = slice_between(&src, "id: referenceHighlightRepeater", "// ── Issue #949");
    assert!(
        highlight.contains("border.color: scene._referenceHighlightColor")
            && !highlight.contains("border.color: scene._accent"),
        "引用描边不得复用选中态的强调色：\n{highlight}"
    );
    assert!(
        highlight.contains("embedShape: modelData.kind === \"embed\"")
            && highlight.contains("Math.min(projected.width, projected.height) / 2")
            && highlight.contains("Math.min(Kirigami.Units.cornerRadius * scene._safeZoom"),
        "引用高亮圆角必须跟随节点缩放，子星图入口必须按整圆描边：\n{highlight}"
    );
}

#[test]
fn starmap_active_scene_highlights_child_starmap_containing_reference_node() {
    let src = read_src("qml/StarMapActiveScene.qml");
    assert!(
        src.contains("readonly property var _referenceTargetStarmapIds:")
            && src.contains("readonly property var _referenceEmbedTargets:")
            && src.contains("function collectAssetReferenceStarmaps(targets, assetId)")
            && src.contains("function starmapSubtreeContainsAny(rootId, targets, memo, visiting)"),
        "引用对端所属星图必须解析到当前画布的子星图入口，包括素材在子图内的实例"
    );
    assert!(
        src.contains("embedHighlights[embedId]")
            && src.contains("delete targets[String(starmapId)]"),
        "当前画布内节点/子图直接命中，位于子星图内的引用节点则点亮对应入口"
    );
}

#[test]
fn writing_tool_rail_reclicking_active_tool_closes_pane() {
    let writing = read_src("qml/WritingWorkspace.qml");
    let handler = slice_between(
        &writing,
        "// 再点当前已展开的工具键收起侧栏，避免只能经底部按钮收起。",
        "onHideRequested:",
    );
    assert!(
        handler.contains("if (root.drawerOpen && root.drawerTool === targetTool)")
            && handler.contains("root.closeToolPane()"),
        "写作区工具轨再次点击当前工具必须收回侧栏：\n{handler}"
    );
    let starmap = read_src("qml/StarMapWorkspace.qml");
    let starmap_handler = slice_between(
        &starmap,
        "// 再点当前已展开的工具键收起侧栏，与底部折叠按钮一致。",
        "onDrawerToggled:",
    );
    assert!(
        starmap_handler.contains("root.toolContentOpen && root.selectedTool === targetTool")
            && starmap_handler.contains("root.closeRightPane()"),
        "星图工作区工具轨再次点击当前工具必须收回侧栏：\n{starmap_handler}"
    );
}

#[test]
fn cover_cards_use_distinct_reference_highlight_color() {
    let card = read_src("qml/HubCoverCard.qml");
    assert!(
        card.contains("property color referenceHighlightColor:")
            && card.contains("border.color: referenceHighlighted ? referenceHighlightColor : accent"),
        "列表卡片的自动引用描边必须使用独立于选中态的颜色属性"
    );
    assert!(
        read_src("qml/StarMapPage.qml").contains("referenceHighlightColor: root.dt.tertiary")
            && read_src("qml/ProjectHomePage.qml").contains("referenceHighlightColor: root.dt.tertiary"),
        "星图/作品封面必须注入主题引用高亮色"
    );
}
