//! Issue #832 评论 5998365709 — Linux_Qt 星图单一输入路由 + 显式根/嵌套身份守卫。
//!
//! 诊断包显示：同一次手势被根 Canvas 的递归命中与 Node/Embed 自带的
//! PointerHandler 同时参与（17 次 `embed_child_content_routed`、多次右键
//! `pointer_press`，但 `connect_begin=0` / `connect_end=0`），Qt 的
//! passive/exclusive grab 切换让 #373 的状态机失去唯一事实源；子星图的一级
//! 身份还靠扫描全部 graph 的 Embed 反推。
//!
//! 本文件锁住重构后的结构不变量，防止回退：
//!
//! 1. **输入只有一个主人**：`StarMapInputRouter.qml` 是整棵星图唯一的原始输入层
//!    （铺在根 Canvas 可视内容之上），Node/Embed/Content 不再挂任何业务手势。
//! 2. **命中只有一个入口**：`canvas.hitTargetAtScreen()` → 活动画布的
//!    `hitTargetAtWorld()`；#929 起子星图整块（chrome + 圆内内容）都按父层
//!    `embed` 命中，不再递归进子画布内容，也不产生 `childContent`。
//! 3. **状态提升只允许 Router**：pressPending → move / connect / contextPending /
//!    pan 只由 Router 调用；长按 Timer 在 Router 里；InteractionController 只保存
//!    状态并提供 isPressedTarget/isMovingTarget 给视觉绑定。
//! 4. **身份完整**：press / move / connect 都保存
//!    scenePathKey + kind + id + targetPath，不退化成裸 id。
//! 5. **菜单归属**：右键与空白新建都用 hit.owner 打开该层菜单，子星图内部空白
//!    就在子星图里新建。
//! 6. **根/嵌套身份显式持久化**：Core 索引新增 `root_starmap_ids`；
//!    普通新建写两个集合，嵌套 child 只写 starmap_ids；一级列表直接读索引，
//!    不再扫描 graph 反推；老索引第一次升级时用 Embed/portal 关系迁移一次。
//!
//! QML 组件依赖 qml_resources qrc 与 Rust 注册的上下文属性，无法在本仓库的
//! Rust 测试里实例化，因此按仓库既有惯例（issue801/issue814/issue817/issue822
//! 系列 WHITE_BOX 守卫）读取源码确定性断言；Router 行为另由本地
//! qmltestrunner（QtTest）验证鼠标/触屏/长按/滚轮路径。

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "common/source_guard.rs"]
mod source_guard;

use source_guard::{
    count_occurrences, function_window, linux_qt_root, read_src, starmap_node_delegate_src,
};

const ROUTER: &str = "qml/StarMapInputRouter.qml";
const CANVAS: &str = "qml/StarMapCanvas.qml";
const CONTENT: &str = "qml/StarMapSceneContent.qml";
const ACTIVE_SCENE: &str = "qml/StarMapActiveScene.qml";
const EMBED: &str = "qml/StarMapEmbed.qml";
const INTERACTION: &str = "qml/StarMapInteractionController.qml";
const MAIN_RS: &str = "src/main.rs";
const BUILD_RS: &str = "build.rs";
const CORE_MOD: &str = "../../core/writer_core/src/starmap/mod.rs";
const CORE_MIGRATION: &str = "../../core/writer_core/src/starmap/migration.rs";
const CORE_FACADE: &str = "../../core/writer_core/src/facade/starmap_ops.rs";
const CORE_GRAPH: &str = "../../core/writer_core/src/facade/starmap_ops/graph.rs";
const CORE_DELETE: &str = "../../core/writer_core/src/storage/journal/starmap_delete.rs";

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

// ─────────────────────────────────────────────────────────────────────────
// 1. 输入只有一个主人：Router 是唯一原始输入层
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn router_file_exists_and_is_registered_in_qrc_and_build() {
    assert!(
        linux_qt_root().join(ROUTER).exists(),
        "Issue #832 要求新建 {ROUTER}：整棵星图唯一的原始输入层"
    );

    let main = strip_line_comments(&read_src(MAIN_RS));
    assert!(
        main.contains("qml/StarMapInputRouter.qml"),
        "src/main.rs 必须把 qml/StarMapInputRouter.qml 加进 qrc"
    );
    let build = strip_line_comments(&read_src(BUILD_RS));
    assert!(
        build.contains("qml/StarMapInputRouter.qml"),
        "build.rs 的 rerun-if-changed 必须包含 qml/StarMapInputRouter.qml"
    );
}

#[test]
fn canvas_has_no_raw_input_handlers_left() {
    let canvas = strip_line_comments(&read_src(CANVAS));
    for forbidden in [
        "TapHandler",
        "DragHandler",
        "PinchHandler",
        "WheelHandler",
        "PointHandler",
    ] {
        assert!(
            !canvas.contains(forbidden),
            "StarMapCanvas 不得再挂原始输入 {forbidden}：全部收进唯一 Router"
        );
    }
    // 画布手势全部让位；只保留 errorBanner 上的关闭 affordance（不是画布输入层）。
    assert_eq!(
        count_occurrences(&canvas, "MouseArea"),
        1,
        "Canvas 只允许 errorBanner 上的关闭 MouseArea"
    );
    let banner = slice_between(&canvas, "id: errorBanner", "id: touchContextPreview");
    assert!(
        banner.contains("MouseArea") && banner.contains("canvasArea.clearError()"),
        "唯一的 MouseArea 必须属于 errorBanner，实际片段:\n{banner}"
    );

    let router = strip_line_comments(&read_src(ROUTER));
    for required in [
        "TapHandler",
        "DragHandler",
        "PinchHandler",
        "WheelHandler",
        "PointHandler",
    ] {
        assert!(
            router.contains(required),
            "原始输入必须集中在 Router：缺 {required}"
        );
    }
}

#[test]
fn recursive_delegates_carry_no_business_gestures() {
    for (label, source) in [
        ("节点卡片 delegate", starmap_node_delegate_src()),
        (EMBED, read_src(EMBED)),
        (CONTENT, read_src(CONTENT)),
    ] {
        let src = strip_line_comments(&source);
        for forbidden in [
            "TapHandler",
            "DragHandler",
            "PinchHandler",
            "PointHandler",
            "MouseArea",
        ] {
            assert!(
                !src.contains(forbidden),
                "{label} 不得再挂业务手势 {forbidden}：递归 delegate 不解释输入"
            );
        }
    }

    // Node/Embed 也不再上抛任何手势信号。
    for (label, source) in [
        ("节点卡片 delegate", starmap_node_delegate_src()),
        (EMBED, read_src(EMBED)),
    ] {
        let src = strip_line_comments(&source);
        for forbidden in [
            "itemPressed",
            "moveDelta",
            "leftReleased",
            "touchLongPressed",
            "mouseInteracted",
        ] {
            assert!(
                !src.contains(forbidden),
                "{label} 不得再上抛 {forbidden}：手势信号已整体删除"
            );
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// 2. 命中只有一个入口，子星图不再有 childContent 死区
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn hit_testing_has_one_entry_with_embed_fallback() {
    let canvas = strip_line_comments(&read_src(CANVAS));
    assert_eq!(
        count_occurrences(&canvas, "function hitTargetAtScreen("),
        1,
        "Canvas 必须只有一个命中入口"
    );
    let entry = function_window(&canvas, "function hitTargetAtScreen(", 400);
    assert!(
        entry.contains("scene.hitTargetAtWorld(screenToWorldX(sx), screenToWorldY(sy))"),
        "Canvas 命中入口必须转发给活动画布的单一命中入口 hitTargetAtWorld，实际窗口:\n{entry}"
    );

    // #929 取代 #822：子星图整块（chrome + 圆内内容）都是父画布的 embed 入口，
    // 命中不再递归进子画布，也没有 childContent 死区。
    let active = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert!(
        !active.contains("hitTargetAtScene"),
        "活动画布不得再递归进子画布内容（hitTargetAtScene 已不存在）"
    );
    let hit = function_window(&active, "function hitTargetAtWorld(", 2200);
    assert!(
        single_entry_hit(&hit),
        "单画布命中必须覆盖 节点 → 子星图入口（chrome + 内容）→ 连线，实际窗口:\n{hit}"
    );

    // 唯一输入主人也只有一个命中转发入口。
    let router = strip_line_comments(&read_src(ROUTER));
    assert_eq!(
        count_occurrences(&router, "function hitAt("),
        1,
        "Router 必须只有一个命中转发入口 hitAt"
    );
    assert_eq!(
        count_occurrences(&router, "hitTargetAtScreen("),
        1,
        "Router 只通过 hitAt() 调 canvas.hitTargetAtScreen"
    );
}

/// #929 取代 #822：单张活动画布的命中覆盖 节点 → 子星图入口（chrome 与圆内内容
/// 都算入口）→ 连线；不再递归进子画布，也没有 childContent 死区。
fn single_entry_hit(hit: &str) -> bool {
    hit.contains("graphController.findNodeAt(wx, wy)")
        && hit.contains("findEmbedChromeAt(wx, wy)")
        && hit.contains("findEmbedContentAt(wx, wy)")
        && hit.contains("kind: \"embed\"")
        && hit.contains("graphController.hitTestEdgeScreen(")
        && !hit.contains("hitTargetAtScene")
        && !hit.contains("kind: \"childContent\"")
}

// ─────────────────────────────────────────────────────────────────────────
// 3. 状态提升只允许 Router；长按 Timer 在 Router
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn state_promotion_only_happens_in_the_router() {
    let router = strip_line_comments(&read_src(ROUTER));
    for call in [
        "ic.pressPendingToMove(",
        "ic.pressPendingToConnect(",
        "ic.pressPendingToContextPending(",
        "ic.pressPendingToPan(",
        "ic.contextPendingToConnect(",
        "ic.beginPan()",
    ] {
        assert!(router.contains(call), "状态提升必须在 Router：缺 {call}");
    }
    for (label, source) in [
        (CONTENT, read_src(CONTENT)),
        ("节点卡片 delegate", starmap_node_delegate_src()),
        (EMBED, read_src(EMBED)),
    ] {
        let src = strip_line_comments(&source);
        for forbidden in [
            "pressPendingToMove(",
            "pressPendingToConnect(",
            "pressPendingToContextPending(",
            "pressPendingToPan(",
            "contextPendingToConnect(",
        ] {
            assert!(
                !src.contains(forbidden),
                "{label} 不得自行提升手势状态：{forbidden} 只允许 Router 调用"
            );
        }
    }

    // 长按 Timer 与超时提升都在 Router；InteractionController 不再发 pressTimeout。
    let timer = function_window(&router, "Timer {", 400);
    assert!(
        timer.contains("onTriggered: router.handleLongPress()"),
        "长按 Timer 必须由 Router 触发状态提升，实际窗口:\n{timer}"
    );
    let controller = strip_line_comments(&read_src(INTERACTION));
    assert!(
        !controller.contains("pressTimeout"),
        "InteractionController 不得再保留 pressTimeout：超时归唯一 Router"
    );

    // 视觉绑定只能查询共享状态机；#929 起活着的 Node/Embed delegate 位于
    // 唯一活动画布 StarMapActiveScene，按下视觉同样只读共享状态机。
    let active = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert!(
        active.contains(
            "scene.interactionController.isPressedTarget(scene.scenePathKey, \"node\", nodeData.id)"
        ),
        "活动画布的 Node 按下视觉必须绑定共享 InteractionController.isPressedTarget"
    );
    assert!(
        active.contains(
            "scene.interactionController.isPressedTarget(scene.scenePathKey, \"embed\", embedData.instanceId)"
        ),
        "活动画布的 Embed 按下视觉必须绑定共享 InteractionController.isPressedTarget"
    );

    let node = strip_line_comments(&starmap_node_delegate_src());
    let embed = strip_line_comments(&read_src(EMBED));
    assert!(
        node.contains("interactionController.isPressedTarget(scene.scenePathKey,"),
        "节点卡片 delegate 的按下视觉必须绑定共享 InteractionController.isPressedTarget"
    );
    assert!(
        embed.contains("property bool isPressed: false"),
        "StarMapEmbed 的按下状态必须是活动画布注入的输入属性"
    );
    for (name, src) in [("节点卡片", &node), ("StarMapEmbed", &embed)] {
        assert!(
            !src.contains(".pressed"),
            "{name} 不得再依赖自己的 Handler.pressed 暂停动画"
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────
// 4. press / move / connect 身份完整（scenePathKey + kind + id + targetPath）
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn press_move_connect_keep_full_identity() {
    let controller = strip_line_comments(&read_src(INTERACTION));
    for field in [
        "property string pressScenePathKey",
        "property string pressKind",
        "property string pressId",
        "property var pressTargetPath",
        "property string connectFromScenePathKey",
        "property string connectFromKind",
        "property string connectFromId",
        "property var connectFromPath",
        "property string moveScenePathKey",
        "property string moveKind",
        "property string moveId",
        "property var moveTargetPath",
    ] {
        assert!(
            controller.contains(field),
            "press/move/connect 身份必须完整：缺 {field}"
        );
    }
    assert!(
        controller.contains("function isPressedTarget(")
            && controller.contains("function isMovingTarget("),
        "共享状态机必须提供 isPressedTarget / isMovingTarget 供视觉绑定"
    );

    // Router 的按下登记必须带上完整 targetPath。
    let router = strip_line_comments(&read_src(ROUTER));
    let begin = function_window(&router, "function beginPress(", 1200);
    assert!(
        begin.contains("ic.beginPress(hit.kind, hit.id, hit.targetPath, hit.scenePathKey,"),
        "按下登记必须带完整 targetPath + scenePathKey，实际窗口:\n{begin}"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// 5. 菜单归属：右键/空白新建都作用于命中层
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn context_menus_use_the_hit_layer_owner() {
    let canvas = strip_line_comments(&read_src(CANVAS));
    let dispatch = function_window(&canvas, "function openHitContextMenu(", 2400);
    for kind in ["node", "embed", "edge"] {
        assert!(
            dispatch.contains(&format!("hit.kind === \"{kind}\"")),
            "openHitContextMenu 必须按命中种类开 {kind} 菜单，实际窗口:\n{dispatch}"
        );
    }
    assert!(
        dispatch.contains("hit.owner.selectNode(hit.id)")
            && dispatch.contains("hit.owner.selectEmbed(hit.id)")
            && dispatch.contains("hit.owner.selectEdge(hit.id)"),
        "菜单选中必须作用于 hit.owner（命中层），实际窗口:\n{dispatch}"
    );
    assert!(
        dispatch.contains("openBlankMenu(sx, sy, hit, screenX, screenY)"),
        "空白走该层 openBlankMenu，实际窗口:\n{dispatch}"
    );
    let blank = function_window(&canvas, "function openBlankMenu(", 700);
    assert!(
        blank.contains("menuOwnerContent = hit ? hit.owner : activeScene()"),
        "空白菜单归属层必须是命中层 owner（无命中时兜底当前活动画布），实际窗口:\n{blank}"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// 6. 内联编辑：Router 只让出编辑器实际矩形，不再全局禁用
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn inline_editing_owns_only_editor_rectangle() {
    let router = strip_line_comments(&read_src(ROUTER));
    for old in [
        "readonly property bool editingBlocks:",
        "enabled: !router.editingBlocks",
        "!router.pinchActive && !router.editingBlocks",
    ] {
        assert!(!router.contains(old), "不允许恢复全局禁用输入：{old}");
    }
    for old in [
        "enabled: !router.leftPointerInEditor",
        "enabled: !router.rightPointerInEditor",
    ] {
        assert!(
            !router.contains(old),
            "手势中途不得切换 Handler enabled：{old}"
        );
    }
    for required in [
        "function pointInEditor(",
        "function arbitrateEditorPress(",
        "property bool leftGestureBlocked: false",
        "property bool rightGestureBlocked: false",
        "property bool leftGestureFinished: true",
        "property bool rightGestureFinished: true",
        "onGrabChanged: function(transition, point)",
    ] {
        assert!(
            router.contains(required),
            "必须按实际编辑区域仲裁单次手势：{required}"
        );
    }
    let left_press = function_window(&router, "function beginPress(", 1200);
    let right_press = function_window(&router, "function beginRightPress(", 1200);
    assert!(
        left_press.contains("arbitrateEditorPress(")
            && right_press.contains("arbitrateEditorPress("),
        "左右按下必须在进入业务状态前按实际编辑矩形仲裁"
    );
    for required in [
        "onSingleTapped: function(eventPoint)",
        "router.handleSingleTap(eventPoint,",
        "onDoubleTapped: function(eventPoint)",
        "router.handleDoubleTap(eventPoint,",
    ] {
        assert!(
            router.contains(required),
            "单/双击必须使用信号传入的事件点：{required}"
        );
    }

    let canvas = strip_line_comments(&read_src(CANVAS));
    assert!(
        canvas.contains("property string inlineEditingKey: \"\"")
            && canvas.contains("function setInlineEditingKey(key)"),
        "Canvas 必须汇总内联编辑键"
    );
    for required in [
        "function isInsideNodeEditor(",
        "function commitNodeEditForOutsideGesture(",
    ] {
        assert!(
            canvas.contains(required),
            "Canvas 必须向 Router 暴露真实编辑区域与交接入口：{required}"
        );
    }
    let host = function_window(&canvas, "id: nodeEditOverlayHost", 300);
    assert!(
        host.contains("z: 20"),
        "编辑浮层宿主必须位于输入路由之上，实际窗口:\n{host}"
    );
    let router_item = function_window(&canvas, "id: inputRouter", 300);
    assert!(
        router_item.contains("z: 10"),
        "输入路由必须保持在编辑浮层宿主之下，实际窗口:\n{router_item}"
    );
    // #929：活着的内联编辑在唯一活动画布 StarMapActiveScene 里；SceneContent
    // 退化为只读微缩概览，不再承载 TextInput / 编辑汇总。
    let active = strip_line_comments(&read_src(ACTIVE_SCENE));
    assert!(
        active.contains("property var editOverlayHost: null")
            && active.contains("function editorContainsScenePoint(")
            && active.contains("parent: scene.editOverlayHost ? scene.editOverlayHost : scene"),
        "活动画布必须把唯一编辑器挂到 Canvas 顶层宿主，并按真实矩形判断点击"
    );
    assert!(
        active.contains("onInlineEditingKeyChanged:")
            && active.contains("menuHost.setInlineEditingKey(inlineEditingKey)"),
        "活动画布必须把本层编辑状态汇总到菜单宿主，实际源码缺少"
    );
    assert!(
        active.contains("onItemRemoved: function(index, item)")
            && active.contains("scene.ensureEditingNodeExists()")
            && active.contains("if (editingNodeMissing && !editOverlay.hasDraftChanges)"),
        "编辑中的 delegate 被移除时必须核对节点是否真的删除，模型行刷新不能清掉草稿"
    );
    let content = strip_line_comments(&read_src(CONTENT));
    assert!(
        !content.contains("TextInput"),
        "StarMapSceneContent 不得再承载内联编辑"
    );
    // Issue #984 第二轮复核：输入层不再挂在节点 delegate 内，而是场景级稳定容器。
    let node = strip_line_comments(&starmap_node_delegate_src());
    assert!(
        !node.contains("TextInput") && !node.contains("TextEdit"),
        "节点 delegate 只显示，不得持有编辑输入层"
    );
    assert!(
        active.contains("TextInput {")
            && active.contains("id: titleInput")
            && active.contains("TextEdit {")
            && active.contains("id: bodyEdit"),
        "活动画布的节点内联编辑输入必须保留"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// 7. Core：根/嵌套身份显式持久化
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn index_record_persists_explicit_root_starmap_ids() {
    let src = strip_line_comments(&read_src(CORE_MOD));
    assert!(
        src.contains("pub root_starmap_ids: Vec<String>"),
        "StarMapIndexRecord 必须持久化 root_starmap_ids"
    );
    let roots = function_window(&src, "pub fn list_root_starmaps(", 500);
    assert!(
        roots.contains("idx.root_starmap_ids") && roots.contains("load_starmap_meta("),
        "list_root_starmaps 必须直接读索引里的显式 root id，实际窗口:\n{roots}"
    );
    assert!(
        !roots.contains("filter_root_starmaps") && !roots.contains("StarMapStore"),
        "正常运行列一级列表不得再扫描 graph 反推身份，实际窗口:\n{roots}"
    );

    let create = function_window(&src, "pub fn create_starmap_with_id(", 400);
    assert!(
        create.contains("true,"),
        "普通新建星图必须走 root 登记路径，实际窗口:\n{create}"
    );
    let nested = function_window(&src, "pub fn create_nested_starmap_with_id(", 400);
    assert!(
        nested.contains("false,"),
        "嵌套子星图必须走 nested 创建路径（不写 root），实际窗口:\n{nested}"
    );
    let entry = function_window(&src, "fn create_starmap_entry(", 1200);
    assert!(
        entry.contains("if is_root && !idx.root_starmap_ids.iter().any(")
            && entry.contains("idx.root_starmap_ids.push(meta.starmap_id.clone())"),
        "只有 is_root 的创建路径才写 root_starmap_ids，实际窗口:\n{entry}"
    );
}

#[test]
fn child_embed_creation_uses_nested_entry_and_delete_clears_both_sets() {
    let graph = strip_line_comments(&read_src(CORE_GRAPH));
    let create = function_window(&graph, "pub fn create_starmap_child_embed(", 9000);
    assert!(
        create.contains("crate::starmap::create_nested_starmap_with_id("),
        "create_starmap_child_embed 必须走 nested entry 创建路径，\
         不能先登记成 root 再靠 Embed 关系过滤，实际窗口:\n{create}"
    );

    let delete = strip_line_comments(&read_src(CORE_DELETE));
    let apply = function_window(&delete, "fn apply_starmap_delete_internal(", 3000);
    assert!(
        apply.contains("idx.starmap_ids.retain(|id| id != starmap_id)")
            && apply.contains("idx.root_starmap_ids.retain(|id| id != starmap_id)"),
        "删除星图必须两个集合都移除，实际窗口:\n{apply}"
    );
}

#[test]
fn index_migration_derives_roots_once_from_graph_relations() {
    let src = strip_line_comments(&read_src(CORE_MIGRATION));
    assert!(
        src.contains("pub(crate) const NEW_INDEX_SCHEMA_VERSION: u32 = 4"),
        "index schema 必须升级到 4（在显式 root 集合之上补 legacy portal 误判修复）"
    );
    let migrate = function_window(&src, "pub fn migrate_index(", 3000);
    assert!(
        migrate.contains("derive_root_starmap_ids(app_data_root, &record.starmap_ids)"),
        "老索引第一次升级必须用 Embed/legacy portal 关系迁移出 root 集合，实际窗口:\n{migrate}"
    );
    let derive = function_window(&src, "fn derive_root_starmap_ids(", 1800);
    assert!(
        derive.contains("super::filter_root_starmaps("),
        "迁移必须复用同一份 root 推导规则，实际窗口:\n{derive}"
    );
    assert!(
        derive.contains("store.load_full()"),
        "迁移必须基于完整 graph 关系，实际窗口:\n{derive}"
    );
}

#[test]
fn facade_root_list_reads_index_without_loading_stores() {
    let facade = strip_line_comments(&read_src(CORE_FACADE));
    let list = function_window(&facade, "pub fn list_root_starmaps(", 600);
    assert!(
        list.contains("crate::starmap::list_root_starmaps(&self.app_data_root)"),
        "facade 一级列表必须直接读索引里的显式 root，实际窗口:\n{list}"
    );
    assert!(
        !list.contains("filter_root_starmaps") && !list.contains("ensure_fully_loaded"),
        "一级列表不得为了根身份加载全部 Store，实际窗口:\n{list}"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// 8. Linux UI：一级页仍然只调 list_root_starmaps_json，并在回到 Tab 时刷新
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn starmap_list_page_still_uses_root_list_api() {
    let controller = strip_line_comments(&read_src("qml/StarMapController.qml"));
    assert!(
        controller.contains("api.list_root_starmaps_json()"),
        "StarMapController 必须继续只调 list_root_starmaps_json()"
    );

    let page = strip_line_comments(&read_src("qml/StarMapPage.qml"));
    assert!(
        page.contains("function refreshStarmaps()")
            && page.contains("starMapController.listStarmaps()")
            && page.contains("onVisibleChanged: if (visible) refreshStarmaps()"),
        "一级页每次回到星图 Tab 必须重新取 root 列表，实际源码缺少"
    );
}
