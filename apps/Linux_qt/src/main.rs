// =============================================================================
// main.rs — Linux_qt 客户端应用主入口
// =============================================================================
// QML/C++ 通过 cpp! 和 qmetaobject 宏调用的方法对 Rust 编译器不可见，
// 因此 dead_code、unwrap_used 是误报；测试代码同理。
// Qt FFI 边界大量 u32/i64/f32/f64 类型转换属于平台协议，无法避免。
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless
)]
#![allow(
    clippy::too_many_arguments,
    clippy::module_inception,
    clippy::type_complexity,
    clippy::excessive_nesting,
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::many_single_char_names
)]
#![allow(
    clippy::redundant_closure,
    clippy::redundant_pattern,
    clippy::field_reassign_with_default
)]
#![allow(
    clippy::map_identity,
    clippy::clone_on_copy,
    clippy::needless_range_loop
)]
#![allow(
    clippy::identity_op,
    clippy::bool_assert_comparison,
    clippy::eq_op,
    clippy::double_must_use
)]
#![allow(
    clippy::items_after_test_module,
    clippy::same_functions_in_if_condition
)]
#![allow(
    clippy::option_map_unit_fn,
    clippy::match_same_arms,
    clippy::redundant_field_names
)]
#![allow(
    clippy::get_first,
    clippy::format_in_format_args,
    clippy::let_and_return
)]
#![allow(
    clippy::transmute_ptr_to_ptr,
    clippy::transmute_ptr_to_ref,
    clippy::useless_transmute
)]
#![allow(clippy::len_zero)]
#![allow(clippy::get_unwrap, clippy::redundant_clone)]
#![allow(clippy::if_same_then_else)]
#![allow(
    clippy::question_mark,
    clippy::vec_init_then_push,
    clippy::collapsible_if
)]
#![allow(clippy::manual_clamp, clippy::unnecessary_cast)]
#![allow(clippy::wrong_self_convention)]
// 全仓没有任何 #[deprecated] 标记的自家 API，也没有一处真的需要屏蔽
// deprecated 告警；这条 crate 级放行会让将来新引入的 deprecated 调用静默
// 通过，故删除。
//
//
// 引用了什么：
// - qmetaobject：用于提供 Rust 与 Qt/QML 引擎的高性能双向桥接。
// - cpp：允许 Rust 内部嵌入内联 C++ 代码调用 Qt 平台 API。
// - backend：引入 BackendRuntime 和 AppBackend，实现多领域薄后端的聚合管理。
//
// 干什么的：
// - 初始化日志并拦截 Qt 级别的调试/警示日志信息（QMessageLogContext）。
// - 执行 Qt 运行时链接版本安全检查，预防 Qt5 和 Qt6 资源混用。
// - 负责将所有静态 QML 和图形资源嵌入程序二进制文件（qml_resources qrc）。
// - 在加载 main.qml 之前，将领域后端（如 workspaceBackend、syncBackend 等）注册为 Qt Quick 上下文属性。
// - 启动 Qt 事件循环拉起客户端界面。
//
// 被什么引用：
// - 作为 apps/Linux_qt 二进制项目的独立编译与执行起点（main.rs）。
//
// ── 布局边界约束（Issue #920）──
//
// 布局完全由各端 UI 层自己决定：WriterCore 不接收窗口尺寸，也不返回布局模式 /
// 栏宽 / 矩形 bounds / 控件类型 / 导航放置。Qt 端在 QML 里用本地断点 +
// Qt Quick Layouts 自行决定壳层与栏宽。
//
// 本地布局绝对不干预编辑器底层渲染，具体包括：
//   - 不传递到 SujianEditorItem 的 QSG 渲染线程
//   - 不影响光标位置、IME 输入、动画帧率
//   - 不改变 QTextLayout 的排版计算
//   - 不驱动 EditorAnimationOverlay 的动画属性
//
// 编辑器渲染由 EditorController + SujianEditorItem 独立管理，
// 遵守 Qt QSG 线程边界，不受布局断点影响。
// =============================================================================
#![recursion_limit = "8192"]
//! Linux_qt 客户端入口：只负责 Qt/QML 启动、资源注册和顶层 Backend 注册。

use qmetaobject::log::{install_message_handler, QMessageLogContext, QtMsgType};
use qmetaobject::prelude::*;
use qmetaobject::QString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use sujian_linux_qt::app_main_cpp;
use sujian_linux_qt::backend;
use sujian_linux_qt::native::starmap_circle_clip::StarMapCircleClip;
use sujian_linux_qt::native::starmap_edge_layer::StarMapEdgeLayer;
use sujian_linux_qt::native::starmap_grid_item::StarMapGridItem;
use sujian_linux_qt::native::starmap_object_layer::StarMapObjectLayer;
use sujian_linux_qt::sujian_editor_item;

use backend::app_backend::{debug_error_static, debug_log_static, debug_warn_static};
use backend::diagnostics;
use backend::BackendRuntime;

qmetaobject::qrc!(qml_resources, "/" {
    // Pages
    "qml/main.qml" as "main.qml",
    "qml/DesignTokens.qml" as "DesignTokens.qml",
    "qml/HandwritingPreferences.qml" as "HandwritingPreferences.qml",
    "qml/SelectionStyle.qml" as "SelectionStyle.qml",
    "qml/RoundedTextSelection.qml" as "RoundedTextSelection.qml",
    "qml/fonts/LXGWWenKaiLite-Regular.ttf" as "fonts/LXGWWenKaiLite-Regular.ttf",
    "qml/fonts/OFL-LXGW-WenKai-Lite.txt" as "fonts/OFL-LXGW-WenKai-Lite.txt",
    "qml/fonts/SourceHanSerifCN-Regular.otf" as "fonts/SourceHanSerifCN-Regular.otf",
    "qml/fonts/SourceHanSansCN-Regular.otf" as "fonts/SourceHanSansCN-Regular.otf",
    "qml/fonts/OFL-Source-Han-Serif.txt" as "fonts/OFL-Source-Han-Serif.txt",
    "qml/fonts/OFL-Source-Han-Sans.txt" as "fonts/OFL-Source-Han-Sans.txt",
    "qml/HanddrawnCanvas.qml" as "HanddrawnCanvas.qml",
    "qml/HanddrawnPlayback.qml" as "HanddrawnPlayback.qml",
    "qml/HanddrawnThemeSettings.qml" as "HanddrawnThemeSettings.qml",
    "qml/ProjectCard.qml" as "ProjectCard.qml",
    "qml/HubCoverCard.qml" as "HubCoverCard.qml",
    "qml/HubCoverShelf.qml" as "HubCoverShelf.qml",
    "qml/HubCreateCard.qml" as "HubCreateCard.qml",
    "qml/ProjectHomePage.qml" as "ProjectHomePage.qml",
    "qml/HubPageFrame.qml" as "HubPageFrame.qml",
    "qml/HubPageHeader.qml" as "HubPageHeader.qml",
    "qml/HubContentGrid.qml" as "HubContentGrid.qml",
    "qml/CardCollectionPage.qml" as "CardCollectionPage.qml",
    "qml/StarMapPreviewPage.qml" as "StarMapPreviewPage.qml",
    "qml/StarMapCard.qml" as "StarMapCard.qml",
    "qml/StarMapPage.qml" as "StarMapPage.qml",
    "qml/StarMapWorkspace.qml" as "StarMapWorkspace.qml",
    "qml/StarMapWorkspaceNavigationPane.qml" as "StarMapWorkspaceNavigationPane.qml",
    "qml/StarMapWorkspaceToolDrawer.qml" as "StarMapWorkspaceToolDrawer.qml",
    "qml/StarMapWorkspaceLibraryPanels.qml" as "StarMapWorkspaceLibraryPanels.qml",
    "qml/StarMapWorkspaceLibraryController.qml" as "StarMapWorkspaceLibraryController.qml",
    "qml/StarMapWorkspaceTreeController.qml" as "StarMapWorkspaceTreeController.qml",
    "qml/StarMapWorkspaceDialogs.qml" as "StarMapWorkspaceDialogs.qml",
    "qml/StarMapBacklinkOverlay.qml" as "StarMapBacklinkOverlay.qml",
    "qml/ReferenceOverlay.qml" as "ReferenceOverlay.qml",
    // Issue #1014：星图工作区左侧层级导航树；Issue #1048 起由 Rust 行快照
    // 驱动 ListView + 手绘 StarMapTreeRow，不再使用 TreeView delegate。
    "qml/StarMapNavigationTree.qml" as "StarMapNavigationTree.qml",
    "qml/StarMapTreeRow.qml" as "StarMapTreeRow.qml",
    // Issue #1037：全局 / 当前作品素材库目录面板。
    "qml/StarMapLibraryPanel.qml" as "StarMapLibraryPanel.qml",
    // Issue #822: 递归的是星图内容，不是视口。StarMapScene.qml 已删除：
    // 它"每个 Scene 实例自己有一套 panX/panY/zoomLevel"的定义正是要废掉的抽象。
    "qml/StarMapSceneContent.qml" as "StarMapSceneContent.qml",
    "qml/StarMapCanvas.qml" as "StarMapCanvas.qml",
    "qml/StarMapCanvasMenus.qml" as "StarMapCanvasMenus.qml",
    "qml/StarMapCanvasDialogs.qml" as "StarMapCanvasDialogs.qml",
    // Issue #929: 独立画布的活动场景（当前活动图的实时矢量渲染层）。
    // Canvas 直接实例化它，漏登记时开发目录碰巧能找到，打包后组件不存在。
    "qml/StarMapActiveScene.qml" as "StarMapActiveScene.qml",
    "qml/StarMapActiveScenePreview.js" as "StarMapActiveScenePreview.js",
    "qml/StarMapActiveSceneGeometry.js" as "StarMapActiveSceneGeometry.js",
    "qml/StarMapActiveScenePaths.js" as "StarMapActiveScenePaths.js",
    "qml/StarMapActiveSceneReferences.js" as "StarMapActiveSceneReferences.js",
    "qml/StarMapActiveSceneInteraction.js" as "StarMapActiveSceneInteraction.js",
    "qml/StarMapActiveSceneEdgeLayers.qml" as "StarMapActiveSceneEdgeLayers.qml",
    "qml/StarMapActiveSceneEdgeLabel.qml" as "StarMapActiveSceneEdgeLabel.qml",
    "qml/StarMapActiveSceneNodeText.qml" as "StarMapActiveSceneNodeText.qml",
    // Issue #949: 星图穿越过渡的演出状态（唯一时间线：镜头 / 圆环 / 节点展开）
    "qml/StarMapViewportMotion.qml" as "StarMapViewportMotion.qml",
    // Issue #832: 星图唯一原始输入路由（单击/双击/右键/拖动/长按/连线/捏合/滚轮）
    "qml/StarMapInputRouter.qml" as "StarMapInputRouter.qml",
    "qml/StarMapGraphController.qml" as "StarMapGraphController.qml",
    // Issue #984: 普通节点「名称 + 正文」卡片的统一度量函数（QML/JS 共用）
    "qml/StarMapNodeMetrics.js" as "StarMapNodeMetrics.js",
    "qml/StarMapNodeTemplates.js" as "StarMapNodeTemplates.js",
    // Issue #984: 平台文本排版测量（隐藏 Text.forceLayout，图级快照共用）
    "qml/StarMapNodeMeasurer.qml" as "StarMapNodeMeasurer.qml",
    // Issue #798: 星图鼠标交互状态机（瞬时手势状态，不读写 Core）
    "qml/StarMapInteractionController.qml" as "StarMapInteractionController.qml",
    // Issue #814 评论 5935285879: 递归树共享选中状态控制器
    "qml/StarMapSelectionController.qml" as "StarMapSelectionController.qml",
    // Issue #796 评论 5886483653: 子星图 Embed 组件
    "qml/StarMapEmbed.qml" as "StarMapEmbed.qml",
    // Issue #822 评论 5972557963: 跨层连线的宿主规划（纯路径算法）
    "qml/StarMapPathPlanner.js" as "StarMapPathPlanner.js",
    "qml/StarMapGraphModel.js" as "StarMapGraphModel.js",
    "qml/StarMapGraphCommands.js" as "StarMapGraphCommands.js",
    "qml/StarMapGraphEdgePreview.js" as "StarMapGraphEdgePreview.js",
    "qml/StatsPreviewPage.qml" as "StatsPreviewPage.qml",
    "qml/StatsSourcePanel.qml" as "StatsSourcePanel.qml",
    "qml/MotionDisclosure.qml" as "MotionDisclosure.qml",
    "qml/StatCard.qml" as "StatCard.qml",
    // Issue #946：统计页 Explorer 主体组件（时段卡 / 纪录面板），
    // qrc 是显式列表，漏登记时开发目录碰巧能找到、打包后组件不存在。
    "qml/StatsPeriodCard.qml" as "StatsPeriodCard.qml",
    "qml/StatsRecordPanel.qml" as "StatsRecordPanel.qml",
    // Issue #976：展开区的时间范围热力图（不再登记折线趋势组件）。
    "qml/StatsCalendarHeatmap.qml" as "StatsCalendarHeatmap.qml",
    "qml/CreativeHub.qml" as "CreativeHub.qml",
    // Issue #977：一级 / 二级主页面共用的全窗口桌面顶栏。
    "qml/DesktopTopBar.qml" as "DesktopTopBar.qml",
    // Issue #1014：全页面共享的栏宽 / 折叠状态。
    "qml/DesktopLayoutState.qml" as "DesktopLayoutState.qml",
    // Issue #790 评论 5875963057: 全局顶栏公共入口组件
    "qml/GlobalTopActions.qml" as "GlobalTopActions.qml",
    "qml/GlobalSearchOverlay.qml" as "GlobalSearchOverlay.qml",
    "qml/AppController.qml" as "AppController.qml",
    "qml/SyncUiController.qml" as "SyncUiController.qml",
    "qml/SearchNavigationController.qml" as "SearchNavigationController.qml",
    "qml/ProjectInputDialog.qml" as "ProjectInputDialog.qml",
    "qml/SyncFeedbackBanner.qml" as "SyncFeedbackBanner.qml",
    "qml/WindowCloseController.qml" as "WindowCloseController.qml",
    "qml/ProjectController.qml" as "ProjectController.qml",
    "qml/StarMapController.qml" as "StarMapController.qml",
    "qml/WritingWorkspace.qml" as "WritingWorkspace.qml",
    "qml/WritingStatusController.qml" as "WritingStatusController.qml",
    "qml/WritingDraftRestoreController.qml" as "WritingDraftRestoreController.qml",
    "qml/WritingChapterSession.js" as "WritingChapterSession.js",
    "qml/WritingEmptySaveDialog.qml" as "WritingEmptySaveDialog.qml",
    "qml/WritingLeftPaneHandle.qml" as "WritingLeftPaneHandle.qml",
    "qml/WritingToolRailRestoreButton.qml" as "WritingToolRailRestoreButton.qml",
    "qml/WritingWorkspaceShortcuts.qml" as "WritingWorkspaceShortcuts.qml",
    "qml/ChapterFindBar.qml" as "ChapterFindBar.qml",
    "qml/WritingTreeController.qml" as "WritingTreeController.qml",
    // Issue #833 复核3：章节导航内容组件，WritingWorkspace 直接实例化，
    // 漏登记时开发目录碰巧能找到，打包后组件不存在。
    "qml/WritingChapterNavigation.qml" as "WritingChapterNavigation.qml",
    "qml/EditorController.qml" as "EditorController.qml",
    "qml/EditorCorrectionController.qml" as "EditorCorrectionController.qml",
    "qml/EditorSaveController.qml" as "EditorSaveController.qml",
    // Issue #904：编辑区视口层组件，WritingWorkspace 直接实例化，漏登记时开发目录碰巧能找到、打包后组件不存在。
    "qml/EditorViewport.qml" as "EditorViewport.qml",
    // Issue #977：顶栏上移到 main.qml 的 DesktopTopBar，旧工作台外壳组件已删除；
    // WritingFormatGroup 仍是 DesktopTopBar 的写作中间组。
    "qml/WritingFormatGroup.qml" as "WritingFormatGroup.qml",
    "qml/EditorContextMenu.qml" as "EditorContextMenu.qml",
    "qml/ChapterLinksDialog.qml" as "ChapterLinksDialog.qml",
    "qml/TagsPanel.qml" as "TagsPanel.qml",
    "qml/AnnotationLinkPicker.qml" as "AnnotationLinkPicker.qml",
    "qml/StarMapToolRail.qml" as "StarMapToolRail.qml",
    "qml/StarMapToolDrawer.qml" as "StarMapToolDrawer.qml",
    "qml/RightDrawer.qml" as "RightDrawer.qml",
    // Issue #1018：AI 面板顶部只选择本机真实安装的 CLI。
    "qml/AgentCliPicker.qml" as "AgentCliPicker.qml",
    // Issue #1016：写作与星图共用的 AI 会话视图。
    "qml/AiConversationView.qml" as "AiConversationView.qml",
    "qml/AiToolPanel.qml" as "AiToolPanel.qml",
    "qml/CorrectionPanel.qml" as "CorrectionPanel.qml",
    // Issue #825 复核4 第1项：工作台最右竖向工具栏（Core 的 ToolRail 角色）。
    // qrc 是显式列表，漏登记开发目录里可能碰巧能找到，打包后就变成组件不存在。
    "qml/WritingToolRail.qml" as "WritingToolRail.qml",
    "qml/PaneFoldButton.qml" as "PaneFoldButton.qml",
    // Issue #829：底部状态栏（字数 / 进度 / 时间 / 保存状态）。
    // 手稿里它是 Editor 这一列底部的一条信息带，不承担导航。
    "qml/WritingStatusBar.qml" as "WritingStatusBar.qml",
    // Issue #829：左树可折叠分组头（作品名 ∨ / 卷 ∨ / 章纲 ∨）。
    "qml/WritingTreeGroupHeader.qml" as "WritingTreeGroupHeader.qml",
    // Issue #757 评论 5818193510 第 5 点：同步冲突解决面板。
    "qml/SyncConflictPanel.qml" as "SyncConflictPanel.qml",
    "qml/SettingsDialog.qml" as "SettingsDialog.qml",
    "qml/KdeSettingsPage.qml" as "KdeSettingsPage.qml",
    "qml/UserValueSpinBoxDelegate.qml" as "UserValueSpinBoxDelegate.qml",
    "qml/DashboardGrid.qml" as "DashboardGrid.qml",
    "qml/DashboardSection.qml" as "DashboardSection.qml",
    "qml/ActionRegistryPage.qml" as "ActionRegistryPage.qml",
    "qml/SyncPage.qml" as "SyncPage.qml",
    "qml/SyncMessageKeys.qml" as "SyncMessageKeys.qml",
    "qml/EmptyWorkspace.qml" as "EmptyWorkspace.qml",
    // Components
    // Issue #965：稳定界面的轻量交互动效组件。
    "qml/MotionTokens.qml" as "MotionTokens.qml",
    "qml/MotionToolButton.qml" as "MotionToolButton.qml",
    "qml/MotionDialog.qml" as "MotionDialog.qml",
    "qml/ProofReplayDialog.qml" as "ProofReplayDialog.qml",
    "qml/StarMapProofReplayDialog.qml" as "StarMapProofReplayDialog.qml",
    "qml/MotionMenu.qml" as "MotionMenu.qml",
    "qml/MotionPopup.qml" as "MotionPopup.qml",
    "qml/SectionHeader.qml" as "SectionHeader.qml",
    "qml/DesktopWheelScrollHandler.qml" as "DesktopWheelScrollHandler.qml",
    "qml/WorkspaceTree.qml" as "WorkspaceTree.qml",
    "qml/CreateProjectDialog.qml" as "CreateProjectDialog.qml",
    "qml/StatusPill.qml" as "StatusPill.qml",
    // Issue #1030：星图原生 QSG 着色器直接编译进 qrc，安装后不再依赖进程临时文件。
    "src/native/shaders/starmap_edge.vert.qsb" as "shaders/starmap_edge.vert.qsb",
    "src/native/shaders/starmap_edge.frag.qsb" as "shaders/starmap_edge.frag.qsb",
    "src/native/shaders/starmap_object.vert.qsb" as "shaders/starmap_object.vert.qsb",
    "src/native/shaders/starmap_object.frag.qsb" as "shaders/starmap_object.frag.qsb",
    "src/native/shaders/starmap_grid.vert.qsb" as "shaders/starmap_grid.vert.qsb",
    "src/native/shaders/starmap_grid.frag.qsb" as "shaders/starmap_grid.frag.qsb",
    "resources/icons/sujian.svg" as "icons/sujian.svg",
    "resources/icons/top-search.svg" as "icons/top-search.svg",
    "resources/icons/top-settings.svg" as "icons/top-settings.svg",
    "resources/icons/top-sync.svg" as "icons/top-sync.svg",
    "resources/icons/starmap-add.svg" as "icons/starmap-add.svg",
    "resources/icons/starmap-close.svg" as "icons/starmap-close.svg",
    "resources/icons/starmap-chevron-left.svg" as "icons/starmap-chevron-left.svg",
    "resources/icons/starmap-chevron-right.svg" as "icons/starmap-chevron-right.svg",
    // i18n translations
    "i18n/zh_CN.qm" as "i18n/zh_CN.qm",
});

static QML_LOAD_FAILED: AtomicBool = AtomicBool::new(false);
/// Issue #1073：常驻 Qt message handler 在启动加载期之外只写共享诊断，
/// 不再把运行期 QML 错误误判成启动失败或重复写启动日志。
static QML_LOAD_PHASE: AtomicBool = AtomicBool::new(false);
static QML_HUB_HEADER_MISSING: AtomicBool = AtomicBool::new(false);
static QML_LAST_LOAD_ERROR: OnceLock<Mutex<String>> = OnceLock::new();

// ===== Issue #803: 最早期启动诊断全局句柄 =====
// `StartupDiagnostics` 只含 `PathBuf`（Send+Sync），放进 OnceLock 不需要手写
// unsafe impl Send/Sync。main 最早期 `begin_startup_diagnostics()` 后立刻 set，
// 之后所有 mark（包括 Qt message handler）都通过 helper 访问。
static STARTUP_DIAG: OnceLock<writer_platform_linux::StartupDiagnostics> = OnceLock::new();
static APP_LIFECYCLE_MARKER: OnceLock<PathBuf> = OnceLock::new();

/// 记录一个启动阶段到启动诊断日志。若全局句柄尚未设置（极早期或未初始化），静默跳过。
fn startup_mark(stage: &str, message: &str) {
    if let Some(d) = STARTUP_DIAG.get() {
        d.mark(stage, message);
    }
}

/// 标记进程退出码。
fn startup_mark_exit(code: i32) {
    finish_app_lifecycle(code);
    if let Some(d) = STARTUP_DIAG.get() {
        d.mark_exit(code);
    }
}

/// 为每个进程保留独立的运行标记，既能识别上次未完成的运行，也不把并行运行
/// 的另一个窗口误判成异常退出。
fn begin_app_lifecycle(log_dir: &std::path::Path, session_id: &str) {
    let mut previous_run_unclean = false;
    if std::fs::create_dir_all(log_dir).is_ok() {
        if let Ok(entries) = std::fs::read_dir(log_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Some(pid) = name
                    .strip_prefix("app-running-")
                    .and_then(|name| name.strip_suffix(".marker"))
                    .and_then(|pid| pid.parse::<u32>().ok())
                else {
                    continue;
                };
                if !PathBuf::from(format!("/proc/{pid}")).exists() {
                    previous_run_unclean = true;
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    let marker = log_dir.join(format!("app-running-{}.marker", std::process::id()));
    let _ = APP_LIFECYCLE_MARKER.set(marker.clone());
    let _ = std::fs::write(&marker, session_id.as_bytes());

    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "previous_run_unclean".to_string(),
        serde_json::Value::Bool(previous_run_unclean),
    );
    fields.insert(
        "pid".to_string(),
        serde_json::Value::Number(serde_json::Number::from(std::process::id())),
    );
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: writer_diagnostics::DiagnosticLevel::Info,
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: "app.lifecycle.start".to_string(),
        target: "app.lifecycle".to_string(),
        message: None,
        fields,
    });
}

/// 记录正常退出并等待前序生命周期事件落盘。已知的非零退出也会清理运行标记；
/// 它由启动诊断记录具体退出码，不能算作“未记录退出”。
fn finish_app_lifecycle(code: i32) {
    if code == 0 {
        writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sequence: 0,
            session_id: String::new(),
            level: writer_diagnostics::DiagnosticLevel::Info,
            origin: writer_diagnostics::DiagnosticOrigin::App,
            event: "app.lifecycle.exit".to_string(),
            target: "app.lifecycle".to_string(),
            message: None,
            fields: std::collections::BTreeMap::from([(
                "outcome".to_string(),
                serde_json::Value::String("normal".to_string()),
            )]),
        });
    }
    if writer_diagnostics::flush() {
        if let Some(marker) = APP_LIFECYCLE_MARKER.get() {
            let _ = std::fs::remove_file(marker);
        }
    }
}

fn qt_runtime_version() -> String {
    app_main_cpp::qt_runtime_version()
}

fn qt_build_version() -> String {
    app_main_cpp::qt_build_version()
}

fn fail_if_not_qt6() {
    let version = qt_runtime_version();
    // 只在调试模式或版本异常时输出 Qt 版本信息
    if std::env::var("SUJIAN_EDITOR_DEBUG").is_ok()
        || std::env::var("WRITER_DEBUG").is_ok()
        || !version.starts_with("6.")
    {
        eprintln!("[QtDiagnostics] linked Qt runtime version: {}", version);
    }
    if version.starts_with("5.") {
        eprintln!("Linux binary requires Qt6; Qt5 is no longer supported.");
        startup_mark("qt_runtime_probe_failed", "Qt5 detected, Qt6 required");
        startup_mark_exit(1);
        std::process::exit(1);
    }
    if !version.starts_with("6.") {
        eprintln!(
            "[QtDiagnostics] WARNING: expected Qt6 runtime, got {}",
            version
        );
    }
}

fn remember_qml_load_error(message: &str) {
    let lock = QML_LAST_LOAD_ERROR.get_or_init(|| Mutex::new(String::new()));
    if let Ok(mut last) = lock.lock() {
        *last = message.to_string();
    }
}

fn last_qml_load_error() -> String {
    QML_LAST_LOAD_ERROR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|last| last.clone())
        .unwrap_or_default()
}

extern "C" fn qt_message_handler(msg_type: QtMsgType, context: &QMessageLogContext, msg: &QString) {
    let message = format!("{}", msg);
    // Issue #1073：运行期 QML 错误没有经过诊断入口。常驻 handler 保留
    // Qt 原始 severity、QML 文件/行/函数与 category；启动专用判断只在
    // QML_LOAD_PHASE 内执行，避免运行期 warning 被当成启动失败。
    let mut location = String::new();
    if !context.file().is_empty() {
        location = format!("{}:{}", context.file(), context.line());
    }
    if !context.function().is_empty() {
        location.push_str(&format!(" in {}", context.function()));
    }
    let category = context.category();
    let detail = if location.is_empty() {
        message.clone()
    } else if category.is_empty() {
        format!("{message} ({location})")
    } else {
        format!("{message} ({location}, category={category})")
    };
    let load_phase = QML_LOAD_PHASE.load(Ordering::SeqCst);
    if matches!(msg_type, QtMsgType::QtWarningMsg | QtMsgType::QtCriticalMsg) {
        eprintln!("[Qt WARNING] {message}");
        debug_warn_static("app", "qml_warning_critical", &detail);
        // Qt 消息转成共享 Rust 诊断事件（origin=System），由 writer_diagnostics 接管落盘。
        record_qt_event(
            writer_diagnostics::DiagnosticLevel::Warn,
            "qml_warning_critical",
            &detail,
        );
        if load_phase {
            // Issue #803: 同步写入启动诊断日志，QML import / Qt plugin / QPA 初始化
            // 出问题时 latest.log 里直接能看到。运行期错误不再写启动日志。
            startup_mark("qt_warning_critical", &detail);
            if message.contains("qrc:/main.qml")
                || message.contains("QQmlApplicationEngine failed")
                || message.contains("failed to load component")
                || message.contains("is not installed")
                || message.contains("import requires")
            {
                remember_qml_load_error(&message);
                QML_LOAD_FAILED.store(true, Ordering::SeqCst);
            }
            if message.contains("qrc:/HubPageHeader.qml") && message.contains("No such file") {
                QML_HUB_HEADER_MISSING.store(true, Ordering::SeqCst);
            }
        }
    } else {
        eprintln!("[Qt DEBUG] {message}");
        debug_log_static("app", "qml_debug", &detail);
        record_qt_event(
            writer_diagnostics::DiagnosticLevel::Debug,
            "qml_debug",
            &detail,
        );
    }
}

/// 把 Qt 消息转成共享 Rust 诊断事件（origin=System，平台来源）。
///
/// Qt 消息是平台来源，不自己写文件，只入队 writer_diagnostics 统一后端。
/// Issue #670 评论 5651816143 修改 2：sequence / session_id 由
/// `writer_diagnostics::record_event` 统一补全，此处不再写死 0 / ""。
fn record_qt_event(level: writer_diagnostics::DiagnosticLevel, event: &str, message: &str) {
    use std::collections::BTreeMap;
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        // sequence / session_id 由 writer_diagnostics::record_event 统一补全
        // （Issue #670 评论 5651816143 修改 2）。
        sequence: 0,
        session_id: String::new(),
        level,
        origin: writer_diagnostics::DiagnosticOrigin::System,
        event: event.to_string(),
        target: "qt".to_string(),
        message: Some(message.to_string()),
        fields: BTreeMap::new(),
    });
}

fn probe_hub_header_resource() {
    if !app_main_cpp::qrc_resource_exists(":/HubPageHeader.qml") {
        debug_error_static(
            "app",
            "qml_resource_probe",
            "qrc:/HubPageHeader.qml missing from embedded qrc",
        );
    }
}

fn set_application_icon() {
    app_main_cpp::set_application_icon();
}

fn log_input_method_diagnostics() {
    app_main_cpp::log_input_method_diagnostics();
}

const QRC_RESOURCE_REVISION: &str = concat!(env!("CARGO_PKG_VERSION"), ":qml_resources_v1");

struct DesktopRuntimeProfile {
    runtime_profile: String,
    qt_runtime_version: String,
    qt_build_version: String,
    qml_entry: String,
    qml_import_path: String,
    qt_plugin_path: String,
    qrc_revision: String,
    platform_name: String,
    input_method_module: String,
    bundled_qt: bool,
}

impl DesktopRuntimeProfile {
    fn collect(qt_version: &str, qml_entry: &str) -> Self {
        let appimage = std::env::var_os("APPIMAGE").is_some();
        let bundled_qt = appimage;
        // Issue #729 评论 5764768372：区分 linux-rpm 与 linux-debug。
        // 用 diagnostics::effective_package_type() 判断 rpm（编译期 env!("PACKAGE_TYPE")
        // 或运行时 AppImage 检测），不读运行时 std::env::var("SUJIAN_PACKAGE_TYPE")
        // （该变量只在构建阶段导出，运行时没有）。RPM 构建时 build.rs 设
        // PACKAGE_TYPE=rpm，编译进二进制后常驻。
        let pkg_type = crate::backend::diagnostics::effective_package_type();
        let runtime_profile = if appimage {
            "linux-appimage"
        } else if pkg_type == "rpm" {
            "linux-rpm"
        } else {
            "linux-debug"
        };
        let qt_plugin_path =
            std::env::var("QT_PLUGIN_PATH").unwrap_or_else(|_| "<unset>".to_string());
        let qml_import_path = std::env::var("QML2_IMPORT_PATH")
            .or_else(|_| std::env::var("QML_IMPORT_PATH"))
            .unwrap_or_else(|_| "<unset>".to_string());
        let platform_name = app_main_cpp::qt_platform_name();
        let input_method_module = std::env::var("QT_IM_MODULE")
            .or_else(|_| std::env::var("QT_IM_MODULES"))
            .unwrap_or_else(|_| "<unset>".to_string());

        Self {
            runtime_profile: runtime_profile.to_string(),
            qt_runtime_version: qt_version.to_string(),
            qt_build_version: qt_build_version(),
            qml_entry: qml_entry.to_string(),
            qml_import_path,
            qt_plugin_path,
            qrc_revision: QRC_RESOURCE_REVISION.to_string(),
            platform_name,
            input_method_module,
            bundled_qt,
        }
    }

    fn summary(&self) -> String {
        format!(
            "runtimeProfile={} qtRuntimeVersion={} qtBuildVersion={} qmlEntry={} qmlImportPath={} qtPluginPath={} qrcRevision={} platformName={} inputMethodModule={} bundledQt={}",
            self.runtime_profile,
            self.qt_runtime_version,
            self.qt_build_version,
            self.qml_entry,
            self.qml_import_path,
            self.qt_plugin_path,
            self.qrc_revision,
            self.platform_name,
            self.input_method_module,
            self.bundled_qt
        )
    }
}

fn log_desktop_runtime_profile(qt_version: &str, qml_entry: &str) {
    let profile = DesktopRuntimeProfile::collect(qt_version, qml_entry);
    let summary = profile.summary();
    debug_log_static("app", "desktop_runtime_profile", &summary);
    // 应用内部事件，由 writer_diagnostics 接管落盘。
    log::info!(target: "app", "desktop_runtime_profile: {}", summary);

    // 收集 RuntimeInfo 和 SystemInfo 并注入 diagnostics 模块
    let runtime_info = collect_runtime_info(&profile);
    let system_info = collect_system_info();
    diagnostics::set_runtime_info(runtime_info);
    diagnostics::set_system_info(system_info);
}

/// 从 DesktopRuntimeProfile 转换为 diagnostics::RuntimeInfo
fn collect_runtime_info(profile: &DesktopRuntimeProfile) -> diagnostics::RuntimeInfo {
    diagnostics::RuntimeInfo {
        qt_runtime_version: profile.qt_runtime_version.clone(),
        qt_build_version: profile.qt_build_version.clone(),
        qpa_platform: profile.platform_name.clone(),
        input_method_module: profile.input_method_module.clone(),
        bundled_qt: profile.bundled_qt,
        // #665 评论 5643315523：使用运行时有效 packageType，与 bundled_qt（运行时
        // APPIMAGE 检测）语义一致，消除编译期 env!("PACKAGE_TYPE") 与运行时
        // APPIMAGE 的语义冲突。
        package_type: diagnostics::effective_package_type().to_string(),
        rustc_version: env!("RUSTC_VERSION").to_string(),
    }
}

/// 通过 QSysInfo 和环境变量收集系统信息
fn collect_system_info() -> diagnostics::SystemInfo {
    app_main_cpp::collect_system_info()
}
fn install_translator() {
    app_main_cpp::install_translator();
}

unsafe extern "C" {
    fn _exit(status: i32) -> !;
}

fn main() {
    // ===== Issue #803: 最早期启动诊断 — 在一切之前 =====
    // 必须是 main 的第一行：早于 configure_qpa_and_input_method /
    // init_default_config_store / create_platform_services / resolve_platform_init /
    // writer_diagnostics::init。建立诊断目录、写 session 头、安装 panic hook。
    //
    // Issue #803 评论 5905373722：先初始化运行时有效 build identity（只读环境变量
    // APPIMAGE 和编译期常量 BUILD_KEY/PACKAGE_TYPE，不依赖 Qt/QML/Core），确保
    // 启动头里的 build_key/package_type 是真实值而非 unknown/debug。
    diagnostics::init_build_identity();
    let app_version = env!("CARGO_PKG_VERSION");
    let effective_build_key = diagnostics::effective_build_key().to_string();
    let effective_package_type = diagnostics::effective_package_type().to_string();
    let startup_diag = writer_platform_linux::begin_startup_diagnostics(
        app_version,
        &effective_build_key,
        &effective_package_type,
    );
    startup_diag.mark("process_enter", "entered Rust main");
    // 把句柄 move 进全局 OnceLock，之后通过 startup_mark / startup_mark_exit
    // 访问（包括 Qt message handler）。
    let _ = STARTUP_DIAG.set(startup_diag);

    // ===== Issue #729 评论 5762596831 第 1 部分：收口到原生 Wayland 运行环境 =====
    // 在任何 Qt/QML 初始化之前统一设置 QPA 平台和输入法环境变量，
    // 避免误跑 XWayland/xcb。幂等：不覆盖用户已显式设置的环境变量。
    startup_mark("runtime_env_begin", "configure QPA and input method");
    let runtime_env_config =
        sujian_linux_qt::platform::linux_qt::runtime_environment::configure_qpa_and_input_method();
    // 此时尚未初始化 diagnostics 后端，用 eprintln 输出最早期环境收口信息，
    // 后续 debug_log_static 会由 diagnostics 后端接管落盘。
    eprintln!("[RuntimeEnv] {}", runtime_env_config.summary());
    startup_mark("runtime_env_ready", &runtime_env_config.summary());

    // ===== 平台适配层初始化：注入配置存储和同步传输 =====
    startup_mark("platform_store_begin", "init default config store");
    writer_platform_linux::init_default_config_store();
    startup_mark("platform_store_ready", "default config store initialized");

    startup_mark("platform_services_begin", "create platform services");
    let platform_init = match writer_platform_linux::create_platform_services() {
        Ok(services) => {
            sujian_linux_qt::backend::app_backend::set_desktop_platform_init(services.init.clone());
            if let Some(factory) = services.sync_transport_factory {
                sujian_linux_qt::backend::app_backend::set_linux_sync_transport_factory(factory);
            }
            if let Some(secure_storage) = services.secure_storage {
                sujian_linux_qt::backend::app_backend::set_linux_secure_storage(
                    std::sync::Arc::from(secure_storage),
                );
            }
            startup_mark("platform_services_ready", "platform services initialized");
            services.init
        }
        Err(e) => {
            startup_mark(
                "platform_services_failed",
                &format!("create_platform_services failed: {e}"),
            );
            eprintln!("FATAL: create_platform_services failed: {e}");
            std::process::exit(1);
        }
    };

    // 启动后台线程定时刷新网络状态（每 30 秒）
    std::thread::Builder::new()
        .name("net-monitor".into())
        .spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            writer_platform_linux::refresh_network_state();
        })
        .ok();

    // ===== 最早期初始化：初始化统一诊断后端 =====
    // #665 评论 5643315523：运行时有效 build identity 已在 main 最早期通过
    // diagnostics::init_build_identity() 初始化（见上方 Issue #803 评论 5905373722），
    // 此处只标记 writer_diagnostics init 阶段。
    startup_mark("shared_diagnostics_begin", "init writer_diagnostics");
    let session_id = uuid::Uuid::new_v4().to_string();
    writer_platform_linux::init_diagnostics(
        &platform_init,
        diagnostics::effective_build_key().to_string(),
        session_id.clone(),
        // 日志始终开启；加载旧工作区时仅沿用原有的详细程度。
        true,
        true,
    );
    // Issue #1061 第 6 项：诊断后端就绪后启动进程资源采样线程（每 30 秒一条
    // process.resource 事件）；线程内部幂等，spawn 失败只 warn，不影响启动。
    diagnostics::start_process_resource_monitor();
    begin_app_lifecycle(&platform_init.log_dir, &session_id);
    startup_mark("shared_diagnostics_ready", "writer_diagnostics initialized");

    debug_log_static("app", "app_startup", "Sujian application starting...");
    log::info!(target: "app", "app_startup: Sujian application starting...");

    // Issue #729 评论 5762596831 第 1 部分：记录 Wayland/IM 环境收口结果
    debug_log_static("app", "runtime_env_config", &runtime_env_config.summary());
    if runtime_env_config.user_forced_non_wayland_on_wayland {
        debug_warn_static(
            "app",
            "runtime_env_config",
            "Wayland session detected but user explicitly set QT_QPA_PLATFORM to a non-wayland platform (xcb/XWayland); respecting user setting without override",
        );
    }

    // 注入 Qt 运行时版本到 diagnostics 模块（避免运行时调用 qmake 命令）
    startup_mark("qt_runtime_probe_begin", "probe Qt runtime");
    let qt_ver = qt_runtime_version();
    diagnostics::set_qt_version(&qt_ver);
    debug_log_static(
        "app",
        "qt_version",
        &format!("Qt runtime version: {}", qt_ver),
    );

    fail_if_not_qt6();
    qml_resources();
    sujian_editor_item::register_handwriting_preferences();
    sujian_editor_item::register_selection_style();
    probe_hub_header_resource();
    qmetaobject::qml_register_type::<sujian_editor_item::SujianEditorItem>(
        c"Sujian",
        1,
        0,
        c"SujianEditorItem",
    );
    // Issue #949 复核：平台侧圆形裁剪容器，过渡期把子场景 Loader 裁到圆环内。
    qmetaobject::qml_register_type::<StarMapCircleClip>(c"Sujian", 1, 0, c"StarMapCircleClip");
    // Issue #1029：批量连线与背景点阵的平台场景图组件。
    qmetaobject::qml_register_type::<StarMapEdgeLayer>(c"Sujian", 1, 0, c"StarMapEdgeLayer");
    // Issue #1035：节点卡片与子图圆壳的批量场景图图层。
    qmetaobject::qml_register_type::<StarMapObjectLayer>(c"Sujian", 1, 0, c"StarMapObjectLayer");
    qmetaobject::qml_register_type::<StarMapGridItem>(c"Sujian", 1, 0, c"StarMapGridItem");
    startup_mark("qt_runtime_probe_ready", "Qt runtime probed");

    let qml_path = "qrc:/main.qml";
    debug_log_static(
        "app",
        "qml_loading",
        &format!("Loading QML entry: {}", qml_path),
    );

    QML_LOAD_FAILED.store(false, Ordering::SeqCst);
    remember_qml_load_error("");
    // Issue #933: 不再在启动时强制指定 QT_QUICK_CONTROLS_STYLE。Linux KDE/Plasma 上
    // 已安装的 Breeze + Plasma Integration 会自动选择 KDE 官方桌面样式
    // org.kde.desktop；用户显式设置的 QT_QUICK_CONTROLS_STYLE 保持最高优先级。
    // 若确有需要在其它桌面显式指定风格，应使用 KDE 官方的
    // QQuickStyle::setStyle("org.kde.desktop")，并在 QML 引擎 / Qt Quick Controls
    // 初始化之前调用，而不是在这里改写环境变量。
    startup_mark("qml_engine_begin", "create QML engine");
    // Issue #1073：常驻 handler；启动失败判断由 QML_LOAD_PHASE 限定。
    let _previous_handler = install_message_handler(Some(qt_message_handler));
    let mut engine = QmlEngine::new();
    // Issue #736 评论 5777408243 问题3: 运行时 profile 的 Qt/QPA 采样必须在
    // QmlEngine::new()（qmetaobject 0.2.10 内部创建 QApplication，QtWidgets 运行时）
    // 之后才能读到真实的 platformName。
    // 之前在 QmlEngine::new() 之前调用，GUI application 尚未建立，
    // qt_platform_name() 拿不到实际 QPA 平台。环境变量配置仍在最前面（configure_qpa_and_input_method）。
    log_desktop_runtime_profile(&qt_ver, qml_path);
    // Issue #736 评论 5777408243 问题3: Wayland 会话下，若期望值是 wayland
    // 但 GUI application 建立后的实际 platformName 不是 wayland，记录明确错误。
    // Issue #736 评论 5778543593 修改3: 之前只判断 configured_qpa == Some("wayland")，
    // 但 runtime_environment.rs 规定用户原本设置的 QT_QPA_PLATFORM 放进 requested_qpa，
    // 只有程序自己补的值才放进 configured_qpa。如果用户环境本来就是
    // QT_QPA_PLATFORM=wayland，则 requested_qpa = Some("wayland")，configured_qpa = None，
    // 即使 Qt 最后跑成 xcb 也不报 mismatch。现在同时检查 configured_qpa 和 requested_qpa。
    let actual_platform_name = app_main_cpp::qt_platform_name();
    // 本次是否要求 Wayland：程序自动配置为 wayland，或用户 requested_qpa 明确要求 wayland
    let configured_wayland = runtime_env_config.configured_qpa.as_deref() == Some("wayland");
    let requested_wayland = runtime_env_config
        .requested_qpa
        .as_deref()
        .map(|v| v.split(';').any(|p| p.trim() == "wayland"))
        .unwrap_or(false);
    let expects_wayland = configured_wayland || requested_wayland;
    if expects_wayland && actual_platform_name != "wayland" {
        debug_error_static(
            "app",
            "qpa_platform_mismatch",
            &format!(
                "Wayland session expected QT_QPA_PLATFORM=wayland but actual Qt platformName is \"{}\"; \
                 the GUI application did not pick up the configured Wayland QPA",
                actual_platform_name,
            ),
        );
    }
    log_input_method_diagnostics();
    set_application_icon();

    // Install QTranslator for i18n — load compiled .qm from embedded qrc
    // This must happen after QmlEngine::new() (which creates the QApplication)
    // but before loading QML, so that qsTr() calls resolve correctly.
    install_translator();

    let backend_runtime = BackendRuntime::new();
    backend_runtime.register_context_properties(&mut engine);
    startup_mark("qml_engine_ready", "QML engine created");

    startup_mark("qml_load_begin", &format!("load QML: {}", qml_path));
    QML_LOAD_PHASE.store(true, Ordering::SeqCst);
    engine.load_file(qml_path.into());
    QML_LOAD_PHASE.store(false, Ordering::SeqCst);

    // 先判断失败：失败写 qml_load_failed + exit(1)；只有成功后才写 qml_load_ready。
    if QML_LOAD_FAILED.load(Ordering::SeqCst) {
        let last_error = last_qml_load_error();
        eprintln!("QML load failed for {}", qml_path);
        if !last_error.is_empty() {
            eprintln!("Last QML error: {}", last_error);
        }
        eprintln!("Check that QML2_IMPORT_PATH points to Qt6 only, for example /usr/lib64/qt6/qml, and does not include Qt5 paths.");
        debug_error_static(
            "app",
            "qml_load_failed",
            &format!("QML load failed for {}: {}", qml_path, last_error),
        );
        startup_mark(
            "qml_load_failed",
            &format!("QML load failed: {}", last_error),
        );
        startup_mark_exit(1);
        // 加载失败时 QML 引擎里可能已有半成品对象；同样跳过 atexit 清理避免二次崩溃掩盖真实 QML 错误。
        unsafe { _exit(1) };
    }
    startup_mark("qml_load_ready", "QML loaded");

    // QML 成功加载不等于窗口已经显示。旧逻辑在 engine.exec() 之前就写 gui_ready，
    // 会把“即将进入事件循环”误报成“GUI 已就绪”。改为只记录 event_loop_enter，
    // 并让 Qt 在事件循环真正运行 750ms 后把顶层窗口 visible/exposed/geometry
    // 直接输出到 stderr；RPM launcher 会同步收进 startup 日志。
    app_main_cpp::install_window_state_probe();
    app_main_cpp::install_graphics_runtime_probe();
    debug_log_static(
        "app",
        "event_loop_enter",
        "QML loaded; entering Qt event loop, window visibility not yet confirmed",
    );
    startup_mark(
        "event_loop_enter",
        "entering Qt event loop; window visibility not yet confirmed",
    );
    engine.exec();
    // 事件循环已结束：等后台配置写入队列清空（最后一份书签/导航状态）再退出。
    sujian_linux_qt::backend::app_backend::workspace_backend::flush_config_writes();
    // qmetaobject 0.2.10 的 QmlEngine::exec 返回 ()，Qt 事件循环正常退出按 0 处理。
    startup_mark_exit(0);
    // 正常退出时先销毁 QML 引擎（连带 QApplication），再退出进程；
    // std::process::exit 会跳过栈上析构，把 QML 对象留到 Qt atexit
    // 清理时与已析构的 QAccessible/主题插件冲突，关闭窗口时会触发 SIGSEGV。
    drop(engine);
    // Qt 6.12 + org.kde.breeze 在进程退出阶段仍会处理悬挂的 DeferredDelete
    // 并销毁 Breeze 主题对象；配置与启动诊断此前已经同步刷盘，直接用 _exit
    // 跳过 atexit 清理，避免关闭窗口后仍触发崩溃。
    // SAFETY: 退出前所有需要保存的配置与诊断已同步写入，_exit 仅终止当前进程。
    unsafe { _exit(0) };
}
