#![allow(clippy::doc_lazy_continuation)]
//! Qt 星图仍有效的源码级装配检查。
//!
//! 实际鼠标点击、拖线、缩放和编辑框中的滚轮归属见
//! `qml/tst_starmap_connect_gesture.qml`；子图回放与导航见
//! `qml/tst_starmap_nested_history.qml`。连线几何及像素命中由
//! `src/starmap_view/edge_render/tests.rs` 的原生行为测试覆盖。
//! 不为已经替换的渲染阶段或手势内部函数恢复源码字符串断言。

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "common/source_guard.rs"]
mod source_guard;

use source_guard::{count_occurrences, function_window, linux_qt_root, read_src};

const CANVAS: &str = "qml/StarMapCanvas.qml";
const CANVAS_DIALOGS: &str = "qml/StarMapCanvasDialogs.qml";
const ACTIVE_SCENE: &str = "qml/StarMapActiveScene.qml";
const CONTENT: &str = "qml/StarMapSceneContent.qml";
const EMBED: &str = "qml/StarMapEmbed.qml";
const INTERACTION: &str = "qml/StarMapInteractionController.qml";
const MAIN_RS: &str = "src/main.rs";
const BUILD_RS: &str = "build.rs";

/// 去掉整行 `//` 注释，只留可执行语句。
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

/// 取 `start`（含）到 `end`（不含）之间的源码片段；缺任一 marker 直接失败。
fn slice_between(src: &str, start: &str, end: &str) -> String {
    let s = src
        .find(start)
        .unwrap_or_else(|| panic!("missing marker `{start}`"));
    let e = src[s..]
        .find(end)
        .map(|i| s + i)
        .unwrap_or_else(|| panic!("missing marker `{end}`"));
    src[s..e].to_string()
}

#[test]
fn star_map_scene_and_inspector_files_are_deleted() {
    let root = linux_qt_root();
    for rel in ["qml/StarMapScene.qml", "qml/StarMapInspector.qml"] {
        assert!(
            !root.join(rel).exists(),
            "Issue #822 要求删除 {rel}：\
             StarMapScene 的定义是“每个 Scene 实例自带 viewport”，与单一全局视口相反；\
             StarMapInspector 的节点标题编辑已移到节点自身的内联 TextInput"
        );
    }
    assert!(
        root.join(CONTENT).exists(),
        "必须存在新的单层内容容器 qml/StarMapSceneContent.qml"
    );
}

#[test]
fn resource_registration_tracks_deleted_and_new_files() {
    let main = strip_line_comments(&read_src(MAIN_RS));
    assert!(
        main.contains("qml/StarMapSceneContent.qml"),
        "src/main.rs 必须注册新的 qml/StarMapSceneContent.qml"
    );
    assert!(
        !main.contains("qml/StarMapScene.qml"),
        "src/main.rs 不得再注册已删除的 qml/StarMapScene.qml"
    );
    assert!(
        !main.contains("qml/StarMapInspector.qml"),
        "src/main.rs 不得再注册已删除的 qml/StarMapInspector.qml"
    );

    let build = strip_line_comments(&read_src(BUILD_RS));
    assert!(
        build.contains("qml/StarMapSceneContent.qml"),
        "build.rs 的 rerun-if-changed 必须包含 qml/StarMapSceneContent.qml"
    );
    assert!(
        !build.contains("qml/StarMapScene.qml") && !build.contains("qml/StarMapInspector.qml"),
        "build.rs 不得再跟踪已删除的 StarMapScene.qml / StarMapInspector.qml"
    );
}

#[test]
fn only_root_canvas_owns_the_camera_properties() {
    let canvas = read_src(CANVAS);
    assert!(
        canvas.contains("property real panX:") && canvas.contains("property real panY:"),
        "根 StarMapCanvas 必须持有全局相机 panX/panY"
    );
    assert!(
        canvas.contains("property real zoomLevel: 1.0"),
        "根 StarMapCanvas 必须持有全局 zoomLevel"
    );

    // 内容容器与 Embed 都不得自己定义相机。
    for rel in [CONTENT, EMBED] {
        let src = strip_line_comments(&read_src(rel));
        for forbidden in [
            "property real panX:",
            "property real panY:",
            "property real zoomLevel:",
        ] {
            assert!(
                !src.contains(forbidden),
                "{rel} 不得自己定义 {forbidden}：只有根 Canvas 拥有全局相机"
            );
        }
    }
}

#[test]
fn camera_zoom_has_one_entry_used_by_wheel_pinch_and_buttons() {
    let src = read_src(CANVAS);
    // Issue #949 复核：zoomAt 里补了锚点顺序与配对基准的注释，窗口相应放大；
    // 断言内容不变。
    let zoom = function_window(&src, "function zoomAt(", 3600);
    assert!(
        zoom.contains("zoomLevel = target") && zoom.contains("applyPan("),
        "zoomAt 必须是唯一缩放入口，内部改活动画布 zoomLevel 并 applyPan，实际窗口:\n{zoom}"
    );
    assert!(
        zoom.contains("var target = normalizedZoom(requested, zoomLevel)"),
        "zoomAt 必须只经 normalizedZoom 做统一产品范围规范化，实际窗口:\n{zoom}"
    );
    // Issue #1031 第四轮：只保留一套连续投影，缩放范围是唯一产品级边界，
    // 不再在渲染器内部按 1e6 等阈值切换第二套倍率。
    assert!(
        src.contains("readonly property real _minUserZoom: 1.0 / 1024.0")
            && src.contains("readonly property real _maxUserZoom: 1024.0")
            && src.contains("return Math.max(_minUserZoom, Math.min(_maxUserZoom, value))"),
        "缩放范围必须由 Canvas 的唯一相机入口统一约束"
    );
    // #929 复核：连续缩放穿越也从同一入口评估，判定只按入口投影覆盖率
    //（maybeEnterEmbedAt / maybeExitCanvas），zoom 数值本身不是层级依据；
    // 且按缩放方向过滤：只有放大评估进场，只有缩小评估退场（任意层同规则），
    // 避免"缩小经过高覆盖入口却误进子画布"。
    assert!(
        zoom.contains("var zoomingIn = target > oldZoom")
            && zoom.contains("var zoomingOut = target < oldZoom"),
        "zoomAt 必须区分放大/缩小方向，实际窗口:\n{zoom}"
    );
    assert!(
        zoom.contains("if (zoomingIn)")
            && zoom.contains("switched = maybeEnterEmbedAt(screenX, screenY)")
            && zoom.contains("else if (zoomingOut)")
            && zoom.contains("switched = maybeExitCanvas()"),
        "zoomAt 必须方向过滤：仅放大评估进场、仅缩小评估退场（按入口覆盖率评估，不按 zoom 数值），实际窗口:\n{zoom}"
    );
    // #929 第三轮复核：捏合穿越成功后，补偿基准必须记“本帧传入的 nextZoom（旧基准
    // 累计值）”，不能记已被换算成新画布 zoom 的 zoomLevel，否则下一帧
    // requested = switched * (next / base) 换算失效、捏合刚穿越就跳变。
    assert!(
        zoom.contains("_pinchSwitchBaseZoom = nextZoom")
            && zoom.contains("_pinchSwitchCanvasZoom = switched")
            && !zoom.contains("_pinchSwitchBaseZoom = zoomLevel"),
        "捏合穿越后必须以本帧 nextZoom 重设基准配对，不能用新画布 zoomLevel，实际窗口:\n{zoom}"
    );

    // 滚轮/捏合（唯一 Router）与 +/- 按钮（Canvas）都必须走同一个入口。
    let router = read_src("qml/StarMapInputRouter.qml");
    assert!(
        router.contains("canvas.zoomAt(point.position.x, point.position.y, newZoom)"),
        "Router 的滚轮必须调 Canvas 的 zoomAt，不能自己换算 panX/panY"
    );
    assert!(
        router.contains("canvas.zoomAt(centroid.position.x, centroid.position.y,"),
        "Router 的捏合必须走 zoomAt 统一夹取/以中心缩放，不再自己写第二套 pan 公式"
    );
    assert!(
        count_occurrences(&src, "onClicked: zoomAt(") == 2,
        "触屏 +/- 两个按钮都必须调 zoomAt，不能直接写 zoomLevel"
    );
    assert!(
        !router.contains("panX =") && !router.contains("panY ="),
        "Router 不得自己改 panX/panY：相机只有一个入口"
    );
}

#[test]
fn camera_range_and_steps_follow_the_shared_viewport_spec() {
    let src = read_src(CANVAS);
    assert!(
        src.contains("readonly property real _zoomFactor: 1.2"),
        "工具栏必须使用共享乘法步进常量"
    );
    assert!(
        !src.contains("_cameraScaleMin") && !src.contains("_cameraScaleMax"),
        "画布不得再声明 1e-4×/1e5× 产品缩放范围"
    );

    let stripped = strip_line_comments(&src);
    for forbidden in [
        "Math.max(0.35",
        "Math.min(2.5",
        "zoomLevel + 0.15",
        "zoomLevel - 0.15",
    ] {
        assert!(
            !stripped.contains(forbidden),
            "不得再保留旧的产品硬上限/加法步进：{forbidden}"
        );
    }
    // 滚轮乘法步进在唯一 Router 里；Canvas 只提供 zoomAt 纯方法。
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    let wheel = function_window(&router, "onWheel: function(event)", 900);
    assert!(
        wheel.contains("oldZoom * Math.pow(canvas._zoomFactor, delta)"),
        "滚轮必须乘法步进，实际窗口:\n{wheel}"
    );
    assert_eq!(
        count_occurrences(&stripped, "zoomLevel * _zoomFactor"),
        1,
        "+ 按钮必须乘法步进"
    );
    assert_eq!(
        count_occurrences(&stripped, "zoomLevel / _zoomFactor"),
        1,
        "− 按钮必须乘法步进"
    );
}

#[test]
fn scene_path_key_is_required_without_root_default() {
    // #929：递归内容容器已删除，路径身份属于"当前活动画布"。
    let src = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert!(
        src.contains("required property string scenePathKey"),
        "scenePathKey 必须是 required property"
    );
    // 旧 bug：子 Scene 的 pathKey 默认 "root"，初始化期间冒充根层。
    assert!(
        !src.contains("property string scenePathKey: \"root\"")
            && !src.contains("required property string scenePathKey: \"root\""),
        "scenePathKey 不得有默认 \"root\"：这正是诊断包里 depth=1 却记成 pathKey=root 的根因"
    );

    // 根层/子层统一由 Canvas 用 Core 导航路由的 routeKey（根 ID + 完整 segments）
    // 显式注入，不靠任何默认值。
    let canvas = strip_line_comments(&read_src(CANVAS));
    assert!(
        canvas.contains("readonly property string routeKey: routeKeyOf(currentRoute)"),
        "Canvas 必须用 routeKey（根 ID + 完整 segments）作为唯一路由身份"
    );
    let block = slice_between(&canvas, "StarMapActiveScene {", "onNodeSelected:");
    assert!(
        block.contains("scenePathKey: canvasArea.routeKey")
            && block.contains("rootStarmapId: canvasArea.currentRoute.rootStarmapId")
            && block.contains("pathSegments: canvasArea.currentRoute.segments"),
        "活动画布必须由 Canvas 显式传入完整路由身份，实际片段:\n{block}"
    );
}

#[test]
fn camera_transform_lives_in_the_single_projection_entry_only() {
    let canvas = strip_line_comments(&read_src(CANVAS));
    assert!(
        !canvas.contains("id: cameraLayer")
            && !canvas.contains("id: container")
            && !canvas.contains("scale: canvasArea.zoomLevel"),
        "Canvas 不得再保留任何相机 Item transform：相机只以标量注入活动画布"
    );
    assert!(
        canvas.contains("property real zoomLevel: 1.0")
            && canvas.contains("property real panX: 0")
            && canvas.contains("property real panY: 0"),
        "镜头标量必须由 Canvas 持有"
    );

    let scene = strip_line_comments(&read_src(ACTIVE_SCENE));
    for entry in [
        "function worldToScreenX(",
        "function worldToScreenY(",
        "function screenToWorldX(",
        "function screenToWorldY(",
    ] {
        assert_eq!(
            count_occurrences(&scene, entry),
            1,
            "活动画布只能有一个投影入口定义：{entry}"
        );
    }
    let w2s = function_window(&scene, "function worldToScreenX(", 300);
    assert!(
        w2s.contains("width / 2") && w2s.contains("_originWorldX") && w2s.contains("_safeZoom"),
        "worldToScreenX 必须以视口中心为相对原点，实际窗口:\n{w2s}"
    );
    let origin = function_window(&scene, "readonly property real _originWorldX:", 200);
    assert!(
        origin.contains("_finiteQuotient(_finiteDifference(width / 2, panX), _safeZoom)"),
        "相对原点必须由当前镜头现算并做有限收口，实际窗口:\n{origin}"
    );

    // 活动画布不得自己写相机状态：只有投影读取，没有赋值。
    assert!(
        !scene.contains("zoomLevel =") && !scene.contains("panX =") && !scene.contains("panY ="),
        "活动画布不得回写相机：镜头只从 Canvas 注入"
    );
}

#[test]
fn hit_testing_has_one_entry_returning_the_active_canvas_hit() {
    let src = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert_eq!(
        count_occurrences(&src, "function hitTargetAtWorld("),
        1,
        "活动画布只能有一个命中入口定义"
    );
    let hit = function_window(&src, "function hitTargetAtWorld(", 2600);
    let i_node = hit
        .find("var node = graphController.findNodeAt(")
        .expect("命中入口必须先查节点");
    let i_chrome = hit
        .find("var chrome = findEmbedChromeAt(")
        .expect("命中入口必须再查 embed chrome");
    let i_inside = hit
        .find("var inside = findEmbedContentAt(")
        .expect("命中入口必须再查 embed 内容区");
    let i_edge = hit
        .find("edge = graphController.hitTestEdgeScreen(")
        .expect("命中入口最后必须查连线");
    assert!(
        i_node < i_chrome && i_chrome < i_inside && i_inside < i_edge,
        "命中顺序必须 node → embed chrome → embed content → edge → blank，实际窗口:\n{hit}"
    );
    assert_eq!(
        count_occurrences(&hit, "kind: \"embed\""),
        2,
        "embed chrome 与内容区都必须落成 embed 入口命中，实际窗口:\n{hit}"
    );
    assert!(
        !hit.contains("childContent") && !hit.contains("renderDetail"),
        "不得再返回 childContent / 依赖子层 renderDetail：整个圆都是入口，实际窗口:\n{hit}"
    );
    for field in [
        "owner: scene",
        "scenePathKey: scenePathKey",
        "starmapId: starmapId",
    ] {
        assert!(
            hit.contains(field),
            "命中结果必须带 {field}，调用方要靠它把行为路由回归属层，实际窗口:\n{hit}"
        );
    }
    assert!(
        hit.contains("targetPath: embedPath("),
        "embed 命中必须带完整 targetPath（进子画布 / 连线都用它），实际窗口:\n{hit}"
    );
}

#[test]
fn canvas_routes_all_hit_consumers_through_the_single_active_scene_entry() {
    let src = strip_line_comments(&read_src(CANVAS));
    let entry = function_window(&src, "function hitTargetAtScreen(", 400);
    assert!(
        entry.contains("scene.hitTargetAtWorld(screenToWorldX(sx), screenToWorldY(sy))"),
        "Canvas 必须只有一个命中入口，从当前活动画布开始，实际窗口:\n{entry}"
    );
    assert_eq!(
        count_occurrences(&src, "function hitTargetAtScreen("),
        1,
        "Canvas 只能有一个命中入口定义"
    );

    // 根 Canvas 不再自己只认识本层几何。
    for forbidden in [
        "graphController.findNodeAt",
        "findEmbedChromeAt",
        "findEmbedContentAt",
        "hitTestEdge",
        "hitPointerAtScreen",
    ] {
        assert!(
            !src.contains(forbidden),
            "Canvas 不得再直接调用 {forbidden}：命中一律走 hitTargetAtScreen 单入口"
        );
    }

    // 唯一输入主人 Router 的每个入口都经 hitAt() 走同一个命中函数。
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    assert_eq!(
        count_occurrences(&router, "function hitAt("),
        1,
        "Router 必须只有一个命中转发入口 hitAt"
    );
    assert!(
        count_occurrences(&router, "hitAt(") >= 5,
        "按下/单击/双击/右键都必须走同一个命中入口，实际 {} 处",
        count_occurrences(&router, "hitAt(")
    );
    assert_eq!(
        count_occurrences(&router, "hitTargetAtScreen("),
        1,
        "Router 只通过 hitAt() 一个入口调 canvas.hitTargetAtScreen"
    );
    // 命中不再按旧场景身份分流。
    for forbidden in ["pathKey === \"root\"", "childOwnerAtScreen"] {
        assert!(
            !router.contains(forbidden),
            "Router 不得再按旧场景身份分流命中：{forbidden}"
        );
    }
}

#[test]
fn blank_right_click_creates_in_the_active_canvas_world_coords() {
    let src = strip_line_comments(&read_src(ACTIVE_SCENE));
    for expected in [
        "function createNodeWithName(name, sceneX, sceneY)",
        "function createSubStarmapWithName(name, sceneX, sceneY)",
    ] {
        assert!(
            src.contains(expected),
            "菜单归属层必须自己提供 {expected}：活动画布可以直接新建内容，不需要第二个 Canvas"
        );
    }
    let create_node = function_window(&src, "function createNodeWithName(", 400);
    assert!(
        create_node.contains("var spawn = findFreeSpawnPoint(sceneX, sceneY)")
            && create_node.contains("graphController.createNode(name, spawn.x, spawn.y)"),
        "新建节点必须写进归属层自己的 GraphController（本层坐标就是 authored world 坐标），\
         实际窗口:\n{create_node}"
    );
    let create_sub = function_window(&src, "function createSubStarmapWithName(", 500);
    assert!(
        create_sub.contains("var spawn = findFreeSpawnPoint(sceneX, sceneY)")
            && create_sub.contains("graphController.createSubStarmapAt(name, spawn.x, spawn.y)"),
        "新建子星图必须写进归属层自己的 GraphController，实际窗口:\n{create_sub}"
    );
    // 旧 scene→local 坐标链（sceneToLocal）与圆内安全区 clamp 在独立画布下整体消失。
    for forbidden in ["sceneToLocal", "clampToContentSafeArea"] {
        assert!(
            !src.contains(forbidden),
            "活动画布 local == world，不得再保留 {forbidden}"
        );
    }
    // Canvas 的新建弹窗（拆到 StarMapCanvasDialogs.qml）把 world 坐标交给命中归属层。
    let dialogs = strip_line_comments(&read_src(CANVAS_DIALOGS));
    assert!(
        dialogs.contains(
            "menuOwnerContent.createNodeWithName(name, contextMenuSceneX, contextMenuSceneY,"
        ) && dialogs.contains(
            "menuOwnerContent.createSubStarmapWithName(name, contextMenuSceneX, contextMenuSceneY)"
        ),
        "Canvas 空白新建弹窗必须把 world 坐标交给命中归属层"
    );
}

#[test]
fn interaction_controller_has_explicit_press_pending_arbitration() {
    let src = strip_line_comments(&read_src(INTERACTION));

    assert!(
        src.contains("property string pointerMode: \"idle\""),
        "InteractionController 必须保留 pointerMode 作为唯一状态入口"
    );
    let begin_press = function_window(&src, "function beginPress(", 700);
    assert!(
        begin_press.contains("pointerMode = \"pressPending\""),
        "按下节点/子星图 chrome 必须进入 pressPending，实际窗口:\n{begin_press}"
    );
    for field in [
        "pressScenePathKey",
        "pressKind",
        "pressId",
        "pressTargetPath",
    ] {
        assert!(
            src.contains(&format!("property string {field}: \"\""))
                || src.contains(&format!("property var {field}: null")),
            "pressPending 必须记录 {field}：归属层、完整 targetPath 都要记下来"
        );
    }

    // 两条互斥的提升路径，只能各有一个实现。
    assert!(
        src.contains("function pressPendingToMove(")
            && src.contains("function pressPendingToConnect("),
        "必须显式区分 pressPending -> move 与 pressPending -> connect 两条提升路径"
    );
    let to_move = function_window(&src, "function pressPendingToMove(", 700);
    assert!(
        to_move.contains("pointerMode !== \"pressPending\"") && to_move.contains("return false"),
        "pressPendingToMove 必须在状态不是 pressPending 时拒绝提升（状态只能被提升一次），\
         实际窗口:\n{to_move}"
    );
    let to_connect = function_window(&src, "function pressPendingToConnect(", 700);
    assert!(
        to_connect.contains("pointerMode !== \"pressPending\"")
            && to_connect.contains("return false"),
        "pressPendingToConnect 必须在状态不是 pressPending 时拒绝提升，实际窗口:\n{to_connect}"
    );

    assert!(
        src.contains("function isPressedTarget(") && src.contains("function isMovingTarget("),
        "视觉查询必须由共享状态机提供 isPressedTarget/isMovingTarget：Node/Embed 不再有 Handler.pressed"
    );
    assert!(
        !src.contains("signal pressTimeout()"),
        "长按超时信号必须删除：超时由唯一 Router 的 Timer 调用提升入口"
    );
    assert!(
        !src.contains("Timer {"),
        "长按 Timer 不能挂在 InteractionController 内：它继承 QObject，没有默认属性"
    );
}

#[test]
fn drag_accumulation_is_a_raw_scene_pixel_vector_sum() {
    let src = strip_line_comments(&read_src(INTERACTION));
    assert!(
        src.contains("property real pressDragX: 0") && src.contains("property real pressDragY: 0"),
        "状态机必须按分量累计 pressDragX/pressDragY"
    );
    let note = function_window(&src, "function noteDragDelta(", 500);
    assert!(
        note.contains("pressDragX += dx")
            && note.contains("pressDragY += dy")
            && note.contains("pressDragDistance = Math.hypot(pressDragX, pressDragY)"),
        "累计公式必须是向量和 Math.hypot(pressDragX, pressDragY)，实际窗口:\n{note}"
    );
    assert!(
        !note.contains("pressDragDistance * pressDragDistance"),
        "旧的逐段平方累加公式必须删除"
    );

    // beginPress / cancelPressPending / reset 都必须清分量。
    for marker in [
        "function beginPress(",
        "function cancelPressPending(",
        "function reset(",
    ] {
        let window = function_window(&src, marker, 800);
        assert!(
            window.contains("pressDragX = 0") && window.contains("pressDragY = 0"),
            "{marker} 必须一起清 pressDragX/pressDragY，实际窗口:\n{window}"
        );
    }
}

#[test]
fn release_has_a_single_exit_for_click_move_and_connect() {
    let src = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    let release = function_window(&src, "function finishLeftGesture(", 1800);
    for branch in [
        "if (mode === \"connect\")",
        "else if (mode === \"move\")",
        "else if (mode === \"contextPending\")",
        "else if (mode === \"pressPending\")",
    ] {
        assert!(
            release.contains(branch),
            "finishLeftGesture 必须用一个统一出口覆盖所有状态，缺 {branch}，实际窗口:\n{release}"
        );
    }
    assert!(
        release.contains("owner.finishConnect()") && release.contains("owner.finishMove()"),
        "结束 connect/move 必须走归属层的 finish 出口，实际窗口:\n{release}"
    );
    assert!(
        src.contains("router.handleRelease()") && src.contains("router.handleLeftCancel("),
        "左键正常松手与异常取消都必须走统一收尾出口，实际源码缺少"
    );
}

#[test]
fn only_root_canvas_creates_the_interaction_controller() {
    let canvas = strip_line_comments(&read_src(CANVAS));
    assert_eq!(
        count_occurrences(&canvas, "StarMapInteractionController {"),
        1,
        "整棵递归树只允许根 Canvas 创建一次 StarMapInteractionController"
    );
    assert!(
        canvas.contains("interactionController: canvasArea.sharedInteraction"),
        "根层内容必须拿到同一个共享状态机实例"
    );

    let content = strip_line_comments(&read_src(CONTENT));
    assert!(
        !content.contains("StarMapInteractionController {"),
        "StarMapSceneContent 只能接收 interactionController，不得自己新建第二个状态机"
    );
    let embed = strip_line_comments(&read_src(EMBED));
    assert!(
        !embed.contains("StarMapInteractionController {"),
        "Embed 只能把 interactionController 原样下传，不得自己新建状态机"
    );
}

#[test]
fn long_press_timer_lives_in_the_router_item_not_in_the_qtobject() {
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    assert!(
        router.contains("Timer {")
            && router.contains("running: (router.ic && router.ic.pressTimerActive) || router.emptyLongPressArmed"),
        "长按计时 Timer 必须挂在 Router（Item）里，由共享状态机 pressTimerActive 驱动，实际源码缺少"
    );
    assert!(
        router.contains("interval: router.ic ? router.ic.longPressInterval : 800"),
        "长按阈值必须用共享状态机的 longPressInterval"
    );
    assert!(
        router.contains("onTriggered: router.handleLongPress()"),
        "长按到点必须由唯一 Router 调状态提升，实际源码缺少"
    );

    let canvas = strip_line_comments(&read_src(CANVAS));
    assert!(
        canvas.contains("Application.styleHints.mousePressAndHoldInterval"),
        "长按阈值必须对齐平台系统长按时间，由 Canvas 注入共享状态机"
    );
    assert!(
        !canvas.contains("pressTimeout"),
        "Canvas 不得再保留 pressTimeout 计时/信号：超时归 Router"
    );
}

#[test]
fn connect_end_creates_the_edge_on_the_active_canvas_host() {
    let src = strip_line_comments(&read_src(ACTIVE_SCENE));
    let finish = slice_between(&src, "function finishConnect(", "function finishLink(");
    assert!(
        finish.contains("connectTargetAtWorld(ic.connectMouseX, ic.connectMouseY)"),
        "连线松手必须走活动画布的连线命中入口，实际窗口:\n{finish}"
    );
    let hit = slice_between(
        &src,
        "function connectTargetAtWorld(",
        "function refreshConnectPreview(",
    );
    assert!(
        hit.contains("sx >= 0 && sx < interactiveWidth")
            && hit.contains("sy >= 0 && sy < height")
            && hit.contains("? hitTargetAtWorld(wx, wy) : null"),
        "连线只允许命中可交互画布，范围内沿用同一套命中，实际窗口:\n{hit}"
    );
    assert!(
        finish.contains("toPath = hit.targetPath"),
        "落点必须是命中给出的完整 targetPath，不得退化成 nodeId-only，实际窗口:\n{finish}"
    );
    // 宿主规划由 Core 完成；独立画布只接受"宿主就是本画布"的规划结果。
    assert!(
        finish.contains("planCrossLayerConnection(fromPath, toPath)"),
        "建边必须调用 Core 的跨层宿主规划，实际窗口:\n{finish}"
    );
    assert!(
        finish.contains("if (_planHostIsCurrent(plan))")
            && finish.contains("success = commitEdgeWithPaths(plan.from, plan.to)"),
        "边必须写进 Core 规划的宿主（活动画布）自己的 commitEdgeWithPaths，实际窗口:\n{finish}"
    );
    assert!(
        !finish.contains("findContentByPathSegments") && !src.contains("findContentByPathSegments"),
        "不得再按宿主路径段递归找 Content：子画布不是嵌进父图的坐标空间"
    );
    let host = function_window(&src, "function _planHostIsCurrent(", 500);
    assert!(
        host.contains("plan.hostStarmapId !== starmapId")
            && host.contains("return false")
            && host.contains("_sameSegments(plan.hostSegments || [], pathSegments || [])"),
        "宿主判定必须同时核对宿主 starmapId 与完整 segments（routeKey 语义），\
         实际窗口:\n{host}"
    );

    let commit = function_window(&src, "function commitEdgeWithPaths(", 300);
    assert!(
        commit.contains(
            "return graphController.createEdgeWithPaths(fromPath, toPath, reserveConnectEdgeId())"
        ),
        "活动画布的 commitEdgeWithPaths 必须把边交给自己的 GraphController，\
         实际窗口:\n{commit}"
    );
    assert!(
        finish.contains("\"success\": success"),
        "connect_end.success 必须是真实后端结果，实际窗口:\n{finish}"
    );
    assert!(
        finish.contains("var sameTarget =") && finish.contains("if (!sameTarget)"),
        "自连必须被拒绝，实际窗口:\n{finish}"
    );
}

#[test]
fn path_planner_no_longer_ports_lca_rules() {
    let planner = read_src("qml/StarMapPathPlanner.js");
    for forbidden in [
        "commonScenePathPrefix",
        "resolveItemRef",
        "buildTargetPathForHost",
        "planCrossLayerRelation",
        "terminalSegment",
        "hostSegments.length",
    ] {
        assert!(
            !planner.contains(forbidden),
            "StarMapPathPlanner.js 仍残留 QML 侧宿主规划逻辑：{forbidden}"
        );
    }
    assert!(
        planner.contains("function uiInstanceIdOfSegment("),
        "StarMapPathPlanner.js 必须保留 UI instanceId 映射"
    );

    // #929：调用点从递归 Content 收进唯一活动画布；宿主规划仍全在 Core。
    let scene = read_src(ACTIVE_SCENE);
    assert!(
        scene.contains("planCrossLayerConnection(fromPath, toPath)")
            && scene.contains("plan_cross_layer_connection"),
        "活动画布必须把两条绝对端点路径交给 Core 规划宿主"
    );
    assert!(
        !scene.contains("bindPlanToHost"),
        "活动画布不得再自行绑定点 starmapId（Core 已返回宿主）"
    );

    // 新资源必须进 qrc 和 rerun-if-changed 清单。
    let main = strip_line_comments(&read_src(MAIN_RS));
    assert!(
        main.contains("qml/StarMapPathPlanner.js"),
        "src/main.rs 必须注册 qml/StarMapPathPlanner.js"
    );
    let build = strip_line_comments(&read_src(BUILD_RS));
    assert!(
        build.contains("qml/StarMapPathPlanner.js"),
        "build.rs 的 rerun-if-changed 必须包含 qml/StarMapPathPlanner.js"
    );
    // Issue #929 的活动画布也必须同时在两边注册。
    for (name, src) in [("src/main.rs", &main), ("build.rs", &build)] {
        assert!(
            src.contains("qml/StarMapActiveScene.qml"),
            "{name} 必须注册 qml/StarMapActiveScene.qml（#929 活动画布）"
        );
    }
}

#[test]
fn node_title_is_edited_inline_with_a_text_input() {
    let src = strip_line_comments(&read_src(ACTIVE_SCENE));
    // Issue #984 第二轮复核：编辑会话收成场景级唯一状态，delegate 只显示。
    assert!(
        src.contains("property string editingNodeId: \"\"")
            && src.contains("property string editingTitleDraft: \"\"")
            && src.contains("property string editingBodyDraft: \"\""),
        "活动画布必须有场景级唯一的名称/正文编辑会话"
    );
    assert!(
        src.contains("id: editOverlay") && src.contains("id: titleInput"),
        "活动画布必须有稳定编辑容器与名称 TextInput"
    );
    assert!(
        src.contains("TextEdit {") && src.contains("id: bodyEdit"),
        "活动画布必须有正文多行 TextEdit"
    );
    assert!(
        src.contains("visible: scene.hasActiveNodeEdit"),
        "编辑层只在场景会话存在时显示并接管输入，实际源码缺少"
    );

    let begin = function_window(&src, "function openNodePresentation(", 2900);
    assert!(
        begin.contains("if (!commitActiveNodeEdit())")
            && begin.contains("return false")
            && begin.contains("editingNodeId = nodeId")
            && begin.contains("editOverlay.requestActivation(hitPoint, true)"),
        "打开新节点前必须先提交旧会话，失败保留原编辑；再建立唯一会话，实际窗口:\n{begin}"
    );
    let commit = slice_between(
        &src,
        "function commitEdit(",
        "readonly property bool hasDraftChanges",
    );
    assert!(
        commit.contains("scene.commitNodeEdit(node,")
            && commit.contains("titleChanged ? nextTitle : null")
            && commit.contains("bodyChanged ? nextBody : null"),
        "提交必须只把真正变化的名称/正文交给归属层保存，实际窗口:\n{commit}"
    );
    let failed = slice_between(
        &commit,
        "if (!result || result.success !== true)",
        "\"success\": true, \"reason\": \"saved\"",
    );
    assert!(
        failed.contains("scene.editingError = result && result.message")
            && failed.contains("return false")
            && !failed.contains("closeEdit()"),
        "保存失败必须保留编辑态并显示错误，实际窗口:\n{failed}"
    );
    let unchanged = slice_between(
        &commit,
        "if (!titleChanged && !bodyChanged)",
        "var result = scene.commitNodeEdit(",
    );
    let close = slice_between(&src, "function closeEdit(", "id: expandAnimation");
    assert!(
        unchanged.contains("closeEdit()")
            && unchanged.contains("return true")
            && close.contains("scene.finishActiveNodeEdit(true)"),
        "无变化提交只退出编辑，不应产生 content 补丁，实际窗口:\n{unchanged}"
    );

    // 名称 Enter 移到正文；Ctrl+Enter/Escape 保存并结束，正文 Enter 保留换行。
    assert!(
        src.contains("Keys.onReturnPressed:")
            && src.contains("Keys.onEnterPressed:")
            && src.contains("Keys.onEscapePressed:")
            && src.contains("event.modifiers & Qt.ControlModifier")
            && src.contains("return editOverlay.commitEdit(true) === true")
            && src.contains("scene.finishActiveNodeEdit()"),
        "结束编辑的按键必须先尝试保存"
    );
    assert!(
        src.contains("onTriggered: editOverlay.commitEdit(false)")
            && src.contains("editOverlay.scheduleAutosave()")
            && src.contains("onInputMethodComposingChanged:")
            && !src.contains("id: saveButton")
            && !src.contains("id: cancelButton"),
        "节点内容应自动保存，同时移除手动保存和取消按钮"
    );
    assert!(
        !src.contains("onAccepted:")
            && !src.contains("onEditingFinished:")
            && src.contains("if (titleInput.inputMethodComposing)"),
        "不得沿用 accepted/editingFinished 自动提交，IME 预编辑期间必须挡住提交"
    );
}

#[test]
fn deleted_scene_canvas_hints_are_cleaned_up() {
    let canvas = read_src(CANVAS);
    assert!(
        !canvas.contains("右键空白处新建节点或子星图"),
        "空画布就是空画布，必须删掉教学占位文案（它只在两个模型都空时出现，\
         掩盖了真正的空图状态）"
    );
}

#[test]
fn drag_threshold_uses_screen_pixels() {
    // 拖动阈值在唯一 Router 里继续吃原始 Qt scene 像素。
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    let drag = function_window(&router, "function handleDragDelta(", 1400);
    assert!(
        drag.contains("ic.noteDragDelta(dx, dy)"),
        "拖动阈值必须继续吃原始 Qt scene 像素，实际窗口:\n{drag}"
    );
    assert!(
        drag.contains("if (ic.pressDragDistance > ic.moveThreshold)"),
        "contextPending 超过触屏阈值才转 connect，实际窗口:\n{drag}"
    );
}

#[test]
fn zoom_buttons_anchor_at_canvas_center() {
    let src = strip_line_comments(&read_src(CANVAS));
    assert_eq!(
        count_occurrences(&src, "zoomAt(canvasArea.width / 2, canvasArea.height / 2,"),
        2,
        "+/- 两个按钮都必须以画布中心为锚点"
    );
    assert!(
        !src.contains("zoomAt(width / 2, height / 2,"),
        "不得再用按钮自己的宽高当缩放锚点"
    );
}

#[test]
fn edge_hit_threshold_is_independent_of_visual_width() {
    let scene = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert!(
        scene.contains("readonly property real _edgeNormalScreenWidth: 1.0")
            && scene.contains("readonly property real _edgeSelectedScreenWidth: 2.4")
            && !scene.contains("_edgeLineWorldWidth"),
        "边线宽必须是固定屏幕像素常量，实际源码不符"
    );
    assert!(
        !scene.contains("_edgeHitThresholdWorld")
            && scene.contains("graphController.hitTestEdgeScreen(")
            && scene.contains("_edgeHitScreenPx"),
        "命中必须直接使用屏幕像素阈值与同一投影，不能再折回 world 阈值"
    );

    let content = strip_line_comments(&read_src(CONTENT));
    let canvas = strip_line_comments(&read_src(CANVAS));
    assert!(
        canvas.contains("readonly property real _edgePreviewScreenWidth: 1.5")
            && canvas
                .contains("readonly property real _edgeScreenStrokeWidth: _edgePreviewScreenWidth")
            && canvas.contains("ctx.lineWidth = canvasArea._edgeScreenStrokeWidth"),
        "连线预览线宽必须跟同一份屏幕像素常量，实际源码不符"
    );
    for (name, src) in [
        ("StarMapActiveScene", &scene),
        ("StarMapSceneContent", &content),
        ("StarMapCanvas", &canvas),
    ] {
        assert!(
            !src.contains("ctx.lineWidth = 2") && !src.contains("lineWidth = 2"),
            "{name} 不得再保留字面量线宽（绘制与命中必须同源）"
        );
    }
}

#[test]
fn pinch_takes_over_the_shared_state_machine() {
    let controller_src = read_src(INTERACTION);
    assert!(
        controller_src
            .contains("idle / pressPending / pan / connect / move / contextPending / pinch"),
        "状态机文档必须包含 pinch 状态"
    );
    let controller = strip_line_comments(&controller_src);
    let begin = function_window(&controller, "function beginPinch()", 300);
    assert!(
        begin.contains("reset()")
            && begin.contains("pointerMode = \"pinch\"")
            && begin.contains("pointerSource = \"touch\""),
        "beginPinch 必须先清单指现场再进 pinch，实际窗口:\n{begin}"
    );
    let end = function_window(&controller, "function endPinch()", 220);
    assert!(
        end.contains("if (pointerMode === \"pinch\")") && end.contains("reset()"),
        "endPinch 必须在 pinch 状态下整体复位，实际窗口:\n{end}"
    );

    // Issue #832：PinchHandler 与单指 Handler 都在唯一 Router 里。
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    let pinch = function_window(&router, "id: pinchHandler", 1300);
    assert!(
        pinch.contains("canvas.resetInteraction()")
            && pinch.contains("canvas.hideTouchPreview()")
            && pinch.contains("router.ic.beginPinch()"),
        "Pinch 激活必须先清瞬时现场再进 pinch，实际窗口:\n{pinch}"
    );
    assert!(
        pinch.contains("router.ic.endPinch()"),
        "Pinch 结束必须复位 pinch 状态，实际窗口:\n{pinch}"
    );

    // 单指业务在 pinch 期间必须整体让位：grab 与 pointerMode 两层都要看。
    let helper = function_window(&router, "readonly property bool pinchActive:", 200);
    assert!(
        helper.contains("pinchHandler.active") && helper.contains("ic.pointerMode === \"pinch\""),
        "必须有一个同时看 grab 与共享状态机的触屏让位判定，实际窗口:\n{helper}"
    );
    let drag = function_window(&router, "function handleDragDelta(", 500);
    assert!(
        drag.contains("if (pinchActive)") && drag.contains("return"),
        "pinch 期间单指拖动必须直接忽略，实际窗口:\n{drag}"
    );
    let single = function_window(&router, "function handleSingleTap(", 400);
    assert!(
        single.contains("if (ic.pointerMode === \"pinch\")") && single.contains("return"),
        "pinch 期间必须拒绝迟到的触屏点选，实际窗口:\n{single}"
    );
    let long_press = function_window(&router, "function handleLongPress(", 300);
    assert!(
        long_press.contains("if (pinchActive)") && long_press.contains("return"),
        "晚到的长按必须拒绝 pinch 状态，实际窗口:\n{long_press}"
    );

    let scene = strip_line_comments(&read_src(ACTIVE_SCENE));
    let begin_edit = function_window(&scene, "function beginInlineEdit(", 300);
    assert!(
        begin_edit.contains("interactionController.pointerMode === \"pinch\"")
            && begin_edit.contains("return"),
        "晚到的双击进入编辑必须拒绝 pinch 状态，实际窗口:\n{begin_edit}"
    );
    let release = function_window(&router, "function finishLeftGesture(", 1800);
    for mode in [
        "\"connect\"",
        "\"move\"",
        "\"contextPending\"",
        "\"pressPending\"",
    ] {
        assert!(
            release.contains(mode),
            "finishLeftGesture 必须继续处理 {mode}，实际窗口:\n{release}"
        );
    }
    assert!(
        !release.contains("\"pinch\" === mode") && !release.contains("if (mode === \"pinch\")"),
        "手势收尾不得把 pinch 当业务状态（缩放结束由 endPinch 复位），实际窗口:\n{release}"
    );
}

#[test]
fn middle_button_pan_entry_is_removed() {
    let router = strip_line_comments(&read_src("qml/StarMapInputRouter.qml"));
    for (name, src) in [
        ("StarMapCanvas", strip_line_comments(&read_src(CANVAS))),
        ("StarMapInputRouter", router.clone()),
    ] {
        assert!(
            !src.contains("Qt.MiddleButton") && !src.contains("\"middle\""),
            "{name} 不得再有中键 press 观察器 / pan 分支 / middle 日志"
        );
    }
    let drag = function_window(&router, "id: dragHandler", 800);
    assert!(
        drag.contains("acceptedButtons: Qt.LeftButton"),
        "Router 的拖动只接受左键，实际窗口:\n{drag}"
    );
}
