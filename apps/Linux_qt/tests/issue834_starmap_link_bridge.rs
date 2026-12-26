#![allow(clippy::doc_lazy_continuation)]
//! Issue #834 — Linux_Qt 星图：超链接改内部跳转 Link、右键补连线、子星图改反色圆形视觉。
//!
//! 本文件锁住本轮结构不变量，防止回退：
//! 1. Rust bridge 有 StarMapLink 的 add/update/delete/list envelope（生成 lk_{uuid}）。
//! 2. backend/starmap_backend/links.rs 存在并注册为 qt_method。
//! 3. GraphController 有 addLink/updateLink/deleteLink/listLinks/createLinkWithPaths。
//! 4. InteractionController 有 linkArmed/connectArmed/beginLinkArmed/beginConnectFromMenu/cancelArmed。
//! 5. 跨层宿主规划收回 Core：PathPlanner 不再持有 LCA 逻辑，SceneContent 调
//!    plan_cross_layer_connection。
//! 6. 活动画布 StarMapActiveScene 有 finishLink/commitLinkWithPaths/listLinksForSource
//!    （#929 取代 #822/#834：SceneContent 退化为只读微缩概览，链接提交跟活动画布走）。
//! 7. Canvas：hyperlinkDialog 已删，星图菜单/弹窗拆到 CanvasMenus/CanvasDialogs；
//!    菜单有"内部链接"和"连线"；
//!    signal 改名 visualFocusChanged（无 focusChanged 撞名）。
//! 8. 子星图入口圆壳由 StarMapObjectLayer 绘制：表面色、反色边框、强调色选中边框。
//!    QML 只放圆内的内容，不绕回 FBO 遮罩。

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "common/source_guard.rs"]
mod source_guard;

use source_guard::read_src;

/// 去掉整行 `//` 注释，只留可执行语句；负向断言不受历史注释影响。
fn strip_line_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| match line.find("//") {
            Some(idx) => &line[..idx],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const BRIDGE: &str = "src/starmap_bridge.rs";
const LINKS_BACKEND: &str = "src/backend/starmap_backend/links.rs";
const BACKEND: &str = "src/backend/starmap_backend.rs";
const GRAPH_CTL: &str = "qml/StarMapGraphController.qml";
const INTERACTION: &str = "qml/StarMapInteractionController.qml";
const PLANNER: &str = "qml/StarMapPathPlanner.js";
const CONTENT: &str = "qml/StarMapSceneContent.qml";
const ACTIVE_SCENE: &str = "qml/StarMapActiveScene.qml";
const CANVAS: &str = "qml/StarMapCanvas.qml";
const CANVAS_MENUS: &str = "qml/StarMapCanvasMenus.qml";
const CANVAS_DIALOGS: &str = "qml/StarMapCanvasDialogs.qml";
const EMBED: &str = "qml/StarMapEmbed.qml";

#[test]
fn link_bridge_envelope_present() {
    let bridge = read_src(BRIDGE);
    // bridge 层 4 个 envelope 函数
    assert!(
        bridge.contains("pub fn add_starmap_link("),
        "bridge 缺 add_starmap_link"
    );
    assert!(
        bridge.contains("pub fn update_starmap_link("),
        "bridge 缺 update_starmap_link"
    );
    assert!(
        bridge.contains("pub fn delete_starmap_link("),
        "bridge 缺 delete_starmap_link"
    );
    assert!(
        bridge.contains("pub fn list_starmap_links("),
        "bridge 缺 list_starmap_links"
    );
    // link_id 用 lk_ 前缀（与 n_/e_/em_/hl_ 模式一致）
    assert!(bridge.contains("lk_{}"), "bridge link_id 未用 lk_ 前缀");
    // import Link DTO
    assert!(
        bridge.contains("StarMapLinkDto"),
        "bridge 未 import StarMapLinkDto"
    );
    assert!(
        bridge.contains("StarMapLinkPatchInputDto"),
        "bridge 未 import StarMapLinkPatchInputDto"
    );
}

#[test]
fn link_backend_module_present() {
    let links = read_src(LINKS_BACKEND);
    assert!(
        links.contains("fn add_starmap_link_json"),
        "links.rs 缺 add_starmap_link_json"
    );
    assert!(
        links.contains("fn list_starmap_links_json"),
        "links.rs 缺 list_starmap_links_json"
    );
    let backend = read_src(BACKEND);
    assert!(
        backend.contains("mod links"),
        "starmap_backend.rs 未注册 mod links"
    );
    assert!(
        backend.contains("add_starmap_link"),
        "starmap_backend.rs 未注册 add_starmap_link qt_method"
    );
}

#[test]
fn graph_controller_link_wrappers_present() {
    let gc = read_src(GRAPH_CTL);
    for f in [
        "function addLink(",
        "function updateLink(",
        "function deleteLink(",
        "function listLinks(",
        "function createLinkWithPaths(",
    ] {
        assert!(gc.contains(f), "GraphController 缺 {}", f);
    }
}

#[test]
fn interaction_armed_state_present() {
    let ic = read_src(INTERACTION);
    for tok in [
        "linkArmed",
        "connectArmed",
        "beginLinkArmed",
        "beginConnectFromMenu",
        "cancelArmed",
    ] {
        assert!(ic.contains(tok), "InteractionController 缺 {}", tok);
    }
}

#[test]
fn planner_no_longer_owns_host_planning() {
    let planner = read_src(PLANNER);
    assert!(
        !planner.contains("function planCrossLayerRelation("),
        "宿主规划已收回 Core，PathPlanner 不得再持有 planCrossLayerRelation"
    );
    assert!(
        !planner.contains("planCrossLayerEdge"),
        "PathPlanner 不得再持有 planCrossLayerEdge 定义"
    );
    assert!(
        planner.contains("function uiInstanceIdOfSegment("),
        "PathPlanner 仍应保留渲染需要的 UI instanceId 映射"
    );
}

#[test]
fn active_canvas_link_commit_present() {
    // #929 取代 #822/#834：可交互画布只剩 StarMapActiveScene，
    // StarMapSceneContent 退化为只读微缩概览，内部链接的提交 / 查询 API
    // 全部跟着活动画布走。
    let sc = strip_line_comments(&read_src(CONTENT));
    for f in [
        "function finishLink(",
        "function commitLinkWithPaths(",
        "function listLinksForSource(",
    ] {
        assert!(
            !sc.contains(f),
            "只读概览 StarMapSceneContent 不得再承载 {f}"
        );
    }
    assert!(
        !sc.contains("plan_cross_layer_connection"),
        "只读概览不得承担跨层宿主规划"
    );

    let active = strip_line_comments(&read_src(ACTIVE_SCENE));
    for f in [
        "function finishLink(",
        "function commitLinkWithPaths(",
        "function listLinksForSource(",
    ] {
        assert!(active.contains(f), "活动画布 StarMapActiveScene 缺 {f}");
    }
    // 宿主规划统一走 Core 的 plan_cross_layer_connection。
    assert!(
        active.contains("planCrossLayerConnection(fromPath, toPath)"),
        "活动画布必须用 Core 的跨层宿主规划"
    );
}

#[test]
fn canvas_link_dialog_and_menu_items_present() {
    let canvas = read_src(CANVAS);
    let menus = read_src(CANVAS_MENUS);
    let dialogs = read_src(CANVAS_DIALOGS);
    // hyperlinkDialog 已删
    assert!(
        !canvas.contains("hyperlinkDialog"),
        "Canvas 仍残留 hyperlinkDialog"
    );
    // linkDialog 已建（弹窗视觉层拆到 StarMapCanvasDialogs.qml）
    assert!(
        dialogs.contains("linkDialog"),
        "StarMapCanvasDialogs 缺 linkDialog"
    );
    // 菜单项（菜单视觉层拆到 StarMapCanvasMenus.qml）
    assert!(
        menus.contains(qstr_internal_link()),
        "StarMapCanvasMenus 菜单缺内部链接项"
    );
    assert!(
        menus.contains(qstr_connect_line()),
        "StarMapCanvasMenus 菜单缺连线项"
    );
    // signal 改名
    assert!(
        canvas.contains("signal visualFocusChanged()"),
        "Canvas 未改名 visualFocusChanged"
    );
    assert!(
        !canvas.contains("signal focusChanged()"),
        "Canvas 仍残留 signal focusChanged()"
    );
}

// qsTr("内部链接") / qsTr("连线") 在源码里带引号，直接断言中文串出现即可。
fn qstr_internal_link() -> &'static str {
    "内部链接"
}
fn qstr_connect_line() -> &'static str {
    "连线"
}

#[test]
fn embed_visual_uses_surface_inverse_and_accent_ring() {
    let active = strip_line_comments(&read_src(ACTIVE_SCENE));
    let layer = active
        .split_once("StarMapObjectLayer {")
        .expect("活动场景必须使用原生对象层")
        .1
        .split_once("\n    }")
        .expect("原生对象层块必须完整")
        .0;
    for (binding, expected) in [
        (
            "embedFillHex",
            "String(scene.overviewDotsOnly ? scene._border : scene.dt.surfaceContainerLow)",
        ),
        (
            "embedBorderHex",
            "String(scene.overviewDotsOnly ? scene._border : scene.dt.inverseSurface)",
        ),
        ("selectedBorderHex", "String(scene._accent)"),
    ] {
        assert!(
            layer
                .lines()
                .any(|line| line.trim() == format!("{binding}: {expected}")),
            "原生对象层的 {binding} 应使用 {expected}"
        );
    }
    assert!(active.contains("readonly property color _accent: dt.accent"));

    let native = strip_line_comments(&read_src("src/native/starmap_object_layer.rs"));
    let geometry = strip_line_comments(&read_src("src/native/starmap_object_layer/geometry.rs"));
    let material = strip_line_comments(&read_src("src/native/starmap_object_layer/shaders.rs"));
    assert!(geometry.contains("self.is_selected(\"embed\", &embed.id)"));
    assert!(geometry.contains("let radius = if circle {\n            half_w.min(half_h)"));
    assert!(native.contains("let (abr, abg, abb) = if active_selected {\n            (sr, sg, sb)"));
    for channel in ["r", "g", "b"] {
        assert!(
            material.contains(&format!("node_border_{channel}, selected_{channel}, embed_border_{channel}, selected_{channel}")),
            "静态入口仅选中时使用强调色边框（{channel}）"
        );
    }
    let fragment = read_src("src/native/shaders/starmap_object.frag");
    assert!(fragment.contains("fwidth(distancePx)"));
    assert!(fragment.contains("smoothstep(-aa, aa, distancePx)"));

    let embed = strip_line_comments(&read_src(EMBED));
    assert!(embed.contains("readonly property real _inscribedSide: _diameter / Math.SQRT2"));
    for removed in [
        "MultiEffect",
        "OpacityMask",
        "ShaderEffectSource",
        "maskedContent",
        "selectionRing",
        "visualEmbed",
    ] {
        assert!(
            !embed.contains(removed),
            "Embed 不得恢复旧渲染路径 {removed}"
        );
    }
}
