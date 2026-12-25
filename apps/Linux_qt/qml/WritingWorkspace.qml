// =============================================================================
// WritingWorkspace.qml - 写作工作区
// =============================================================================
//
// 职责：Linux_qt UI 层（QML 组件）
// 边界：只负责布局和导航（编辑区 + 侧栏 + 工具栏）
// 约束：
//   - 所有业务逻辑委托 EditorController
//   - 通过 WritingTreeController 管理章节树
//   - 不包含保存、格式化等业务操作
//
// 关于布局（Issue #920 / #971）
//
// Linux Qt 始终使用桌面 SplitView + 工具轨骨架；可用宽度不足时只隐藏次要侧栏。
// Core 不接收窗口尺寸，也不返回布局模式 / 栏宽 / bounds / 角色矩形。
//
// 本地布局不直接控制以下内容：
//   - 自研 SujianEditorItem 的 QSG 渲染
//   - 光标和选区的 IME 交互逻辑
//   - QTextLayout 的排版细节
//   - Rust Coordinator → Scene Graph 动画渲染参数
//
// 编辑器交互（包括IME处理）由 EditorController 和 SujianEditorItem
// 直接管理，不走 Qt QSG 渲染管线，不受本地布局断点约束
//
// 组成（Issue #977 起）：
//   全窗口 DesktopTopBar 由 main.qml 统一挂载，不在本页绘制。
//   本页只负责顶栏以下内容区：
//     ChapterNavigation (章节树) | Editor (SujianEditorItem) |
//     RightPane (ToolPane 工具内容 + ToolRail，可分别收起/缩回)
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Sujian 1.0
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt

    MotionTokens { id: motion }
    property var editorBackendRef: null
    property var projectBackendRef: null
    // Issue #709 评论 issue-body-709: 传入 themeController 给 EditorController，
    // 使 logRenderColorProbe 能读取 ThemeController runtime state。
    property var themeController: null
    // Issue #933: 显式注入的设置 / 工作区后端引用，替代页面里裸查全局
    // context property（settingsBackend / workspaceBackend）。由 main.qml 传入。
    property var settingsBackendRef: null
    property var workspaceBackendRef: null
    property var appState: ({})
    // Issue #1064：应用 + 窗口前台状态由 main.qml 注入；纠错 60s 周期只在
    // 前台活动章节上计时。
    property bool applicationForeground: false
    // Issue #1014：由 main.qml 注入的全局桌面布局状态；栏宽与折叠状态都从这里读写。
    property var layoutState: null
    property string pageKey: "writing"
    property string preSyncFlushFailureReason: ""
    // Issue #835：星图后端透传给 RightDrawer（任务 4 已为 RightDrawer 加 starmapBackendRef 属性）。
    // 由 main.qml 注入，WritingWorkspace 只做透传，不在本地伪造星图业务状态。
    property var starmapBackendRef: null
    // Issue #1074：内嵌星图的 required 依赖由 main.qml 注入，这里只透传给 RightDrawer。
    required property var globalLibraryModelRef
    required property var projectLibraryModelRef
    required property var treeBackendRef
    property var annotationBackendRef: null
    property var searchBackendRef: null
    property bool aiAvailable: false
    property bool aiEnabled: false
    // Issue #1014：Agent CLI 后端由 main.qml 注入，透传给 RightDrawer。
    property var agentCliBackendRef: null
    // Issue #1016：写作与星图共用同一个 Agent 会话运行时。
    property var agentRuntimeBackendRef: null
    // Issue #835 评论 6019713847: StarMapPage 需要真实 StarMapController 读根星图，
    // 由 main.qml 注入 globalStarMapController，透传给 RightDrawer.starMapControllerRef。
    property var starMapControllerRef: null
    property var tree: []
    // 左右 pane 的展开意图只是端侧 UI 状态（不进 Core、不进同步）。
    // Issue #829 / #950：手稿里的常驻入口是 starmap / ai / correction；冲突只作为动态附加工具。
    // 不再保留 drawerOpen + drawerTab 两份状态，避免第二套开关。
    // Issue #842 任务3：drawerTool 只表示当前工具选择，不再同时表达折叠状态。
    // Issue #1014：折叠状态存共享 DesktopLayoutState；drawerOpen 表示当前确实可见。
    property string drawerTool: "starmap"
    property bool toolRailHidden: false
    // Issue #1014：折叠状态由共享 DesktopLayoutState 保管，页面切换后保持。
    // layoutState 缺失时退回本地默认值，便于组件单独预览。
    property bool fallbackRightPaneCollapsed: true
    property bool fallbackLeftPaneCollapsed: false
    readonly property bool rightPaneCollapsed: root.layoutState
        ? root.layoutState.isCollapsed(root.pageKey, "right")
        : root.fallbackRightPaneCollapsed
    readonly property bool leftPaneCollapsed: root.layoutState
        ? root.layoutState.isCollapsed(root.pageKey, "left")
        : root.fallbackLeftPaneCollapsed

    function setPaneCollapsed(side, collapsed) {
        if (root.layoutState) {
            root.layoutState.setCollapsed(root.pageKey, side, collapsed)
        } else if (side === "left") {
            root.fallbackLeftPaneCollapsed = collapsed
        } else {
            root.fallbackRightPaneCollapsed = collapsed
        }
    }

    readonly property bool chapterNavigationShown:
        !root.leftPaneCollapsed && root.workbenchFitsFor(true, false)
    readonly property bool toolRailShown: !root.toolRailHidden
        && root.width >= root.editorMinWidth + root.toolRailWidth + root.splitHandleWidth
            + (root.chapterNavigationShown ? root.chapterPaneWidth + root.splitHandleWidth : 0)
    readonly property bool drawerOpen:
        !root.rightPaneCollapsed
        && root.drawerFitsFor(root.chapterNavigationShown, root.toolRailShown)

    // ── Issue #920 / #971：桌面 SplitView 尺寸与次要栏的有效可见状态 ──
    readonly property int chapterPaneWidth: root.layoutState ? root.layoutState.defaultLeftWidth : 240
    // Issue #1016：右栏总最小宽度 = 内容最小宽度 + 工具轨，避免 SplitView
    // 只按内容宽度限制时把工具内容挤窄；具体数值统一读 DesktopLayoutState。
    readonly property int toolPaneContentMinWidth:
        root.layoutState ? root.layoutState.minRightContentWidth : 200
    readonly property int toolPaneMinWidth: toolPaneContentMinWidth + toolRailWidth
    readonly property int toolPaneMaxWidth:
        root.layoutState ? root.layoutState.maxRightContentWidth : 520
    readonly property int toolRailWidth: root.layoutState ? root.layoutState.toolRailWidth : 56
    readonly property int editorMinWidth: root.layoutState ? root.layoutState.contentMinWidth : 240
    // Issue #922：SplitView 原生分隔线宽度（vp）。拖动条由 Qt 接管，只看得到这条线。
    readonly property int splitHandleWidth:
        root.layoutState ? root.layoutState.splitHandleWidth : 6

    // 左章节栏展开/收起用宽度过渡；收起时内容被宿主裁剪，不瞬间消失。
    property real sidebarRevealWidth: root.chapterNavigationShown ? root.chapterPaneWidth : 0
    Behavior on sidebarRevealWidth {
        NumberAnimation { duration: motion.paneMs; easing.type: Easing.OutCubic }
    }

    // 右侧工具栏容器目标宽度：工具内容展开宽度 + 可见工具轨。
    readonly property real rightPaneTargetWidth: {
        var rail = root.toolRailShown ? root.toolRailWidth : 0
        if (!root.drawerOpen)
            return rail
        var saved = root.layoutState
            ? root.layoutState.paneWidth(root.pageKey, "right")
            : root.toolPaneMinWidth
        var contentWidth = Math.max(root.toolPaneContentMinWidth,
            saved - root.toolRailWidth)
        return contentWidth + rail
    }
    // 拖拽结束时跳过宽度动画，避免松手瞬间被旧偏好宽度拉回再补动画。
    property bool rightPaneSnapWidth: false
    property real rightPaneRevealWidth: root.rightPaneTargetWidth
    Behavior on rightPaneRevealWidth {
        enabled: !root.rightPaneSnapWidth && !paneSplitView.resizing
        NumberAnimation { duration: motion.paneMs; easing.type: Easing.OutCubic }
    }

    // 请求展开的面板是否能与正文共存；空间不足时只让面板让位。
    // Issue #1014：右栏宽度已包含 56vp 工具轨，不再单独给工具轨预留宽度。
    // 每个可见 pane 的预算都包含其原生 SplitView 分隔线。
    function workbenchFitsFor(chapterVisible, toolVisible) {
        var needed = (chapterVisible ? root.chapterPaneWidth + root.splitHandleWidth : 0)
                   + (toolVisible ? root.toolPaneMinWidth + root.splitHandleWidth : 0)
                   + root.editorMinWidth
        return root.width >= needed
    }

    // 工具内容面板单独放得下：缩回工具轨时不再为工具轨的宽度预留空间。
    function drawerFitsFor(chapterVisible, railVisible) {
        var needed = (chapterVisible ? root.chapterPaneWidth + root.splitHandleWidth : 0)
                   + (railVisible ? root.toolRailWidth : 0)
                   + root.toolPaneContentMinWidth + root.splitHandleWidth
                   + root.editorMinWidth
        return root.width >= needed
    }

    // 左右栏保存用户展开意图；窄窗只改变有效可见状态，空间恢复后自动还原。
    // 空间不足时始终优先保留正文，再让右工具栏、左章节栏依次让位。

    // Issue #1016：每次实际布局把真实 pane 宽度/可见状态上报给顶栏，顶栏不再
    // 读取“期望宽度”造成与下方 SplitView 错位。
    function reportRenderedPane(side, pane) {
        if (!root.layoutState || !pane)
            return
        root.layoutState.setRenderedPaneWidth(root.pageKey, side,
            pane.visible ? pane.width : 0)
    }

    // 展开侧 pane 是一个「请求」，不是直接写状态：一个属性都不改就把候选组合
    // 先按本地最小宽度算一遍，放得下才整体提交；放不下就什么都不改，
    // 不留「已展开但看不见」的端侧状态，也没有中间态闪烁。
    function requestToolPaneOpen(toolKey, allowCollapseLeft) {
        if (root.toolRailHidden) return;
        var targetLeftCollapsed = root.leftPaneCollapsed;
        var fits = root.workbenchFitsFor(!root.leftPaneCollapsed, true);
        if (!fits && allowCollapseLeft === true) {
            fits = root.workbenchFitsFor(false, true);
            targetLeftCollapsed = true;
        }
        if (!fits) return;
        root.setPaneCollapsed("left", targetLeftCollapsed);
        root.drawerTool = toolKey || "starmap";
        root.setPaneCollapsed("right", false);
    }

    // 左目录栏的展开请求，与右侧对称：必要时让右 pane 让位，仍放不下就不改任何状态。
    function requestChapterNavigationOpen() {
        var targetRightPaneCollapsed = root.rightPaneCollapsed;
        var fits = root.workbenchFitsFor(true, !root.rightPaneCollapsed);
        if (!fits) {
            fits = root.workbenchFitsFor(true, false);
            targetRightPaneCollapsed = true;
        }
        if (!fits) return;
        root.setPaneCollapsed("right", targetRightPaneCollapsed);
        root.setPaneCollapsed("left", false);
    }

    // 关闭方向不会把窗口撑小，永远放得下，直接改状态即可。
    function closeToolPane() {
        root.setPaneCollapsed("right", true);
    }

    // 右栏内嵌星图离开前的节点编辑提交；壳层保存屏障成功后再次确认。
    function flushEmbeddedStarmapEdit() {
        if (!rightDrawerRect || !rightDrawerRect.flushEmbeddedStarmapEdit)
            return true
        return rightDrawerRect.flushEmbeddedStarmapEdit() === true
    }

    function closeChapterNavigation() {
        root.setPaneCollapsed("left", true);
    }

    // ── Issue #977：供 main.qml 的统一 DesktopTopBar 调用的公共动作 ──
    // 顶栏上移后不能再直接访问编辑器内部 id / 设置 backend；由本工作区把
    // 撤销、重做、排版和格式设置收口成公开方法，壳层只负责转发点击。
    readonly property string saveStatus: editorController.saveStatus

    Shortcut {
        sequences: [StandardKey.Save]
        enabled: root.visible && editorViewport.editorItem.activeFocus
            && editorController.chapterId !== "" && !editorController.saveGuardActive()
        autoRepeat: false
        onActivated: {
            editorController.commitActiveImeComposition("manual_save")
            editorController.saveCurrentChapter()
        }
    }

    Shortcut {
        sequences: [StandardKey.Find]
        enabled: root.visible && chapterFind.ready
            && (editorViewport.editorItem.activeFocus || chapterFind.activeFocus)
        autoRepeat: false
        onActivated: chapterFind.openFind(false)
    }

    Shortcut {
        sequences: [StandardKey.Replace]
        enabled: root.visible && chapterFind.ready
            && (editorViewport.editorItem.activeFocus || chapterFind.activeFocus)
        autoRepeat: false
        onActivated: chapterFind.openFind(true)
    }

    function undoActiveEditor() {
        editorViewport.undo()
    }

    function redoActiveEditor() {
        editorViewport.redo()
    }

    function formatActiveEditor() {
        editorController.formatText()
    }

    function setWritingFontSize(size) {
        if (!root.settingsBackendRef) return
        root.settingsBackendRef.setting_font_size = size
        root.settingsBackendRef.debounced_save_local_settings()
    }

    function setWritingLineSpacing(spacing) {
        if (!root.settingsBackendRef) return
        root.settingsBackendRef.setting_line_spacing = spacing
        root.settingsBackendRef.debounced_save_local_settings()
    }

    function toggleWritingFirstLineIndent() {
        if (!root.settingsBackendRef) return
        root.settingsBackendRef.setting_auto_indent_enabled =
            !root.settingsBackendRef.setting_auto_indent_enabled
        root.settingsBackendRef.debounced_save_local_settings()
    }

    // Issue #828：根对象上只能有一个 Component.onCompleted。
    // 底部启动初始化块是唯一入口，这里不再有并列 handler。

    // Project-level ID - set by main.qml, used for tree and create volume/chapter
    property string workspaceProjectId: ""
    // 点击后已请求、正文仍在加载的目标章节：让左树立即高亮跟手，
    // 加载完成、失败或被更新的点击接替时只清理匹配的 id。
    property string pendingChapterId: ""
    // Issue #829：左树顶部分组头要显示作品名。标题从注入的 tree 里找当前作品那一条，
    // 端侧不额外查一次后端——tree 本来就是当前作品的树。
    readonly property string workspaceProjectTitle: {
        var all = root.tree || []
        for (var i = 0; i < all.length; i++) {
            if (all[i] && all[i].type === "project" && all[i].id === root.workspaceProjectId) {
                return all[i].title || ""
            }
        }
        return ""
    }
    // Issue #836：左树顶部作品标题改为静态行，不再有 projectGroupCollapsed /
    // outlineGroupExpanded 两个折叠状态。卷仍走 WritingTreeGroupHeader 的展开/收起。
    onWorkspaceProjectIdChanged: {
        // Issue #762 评论 5826175490 第 3 点：切换作品时立即刷新冲突。
        // 旧的 conflictPath 属于上一个作品，先清掉避免在新作品里误选中；
        // 外部（SyncPage 全局入口）随后会用 openConflictPath() 给出目标路径。
        root.conflictPath = ""
        root.refreshConflictList()
        root.todayTypedChars = 0
        root.pendingStatusRequestId = 0
        Qt.callLater(root.refreshWritingStatusData)
        // Issue #770 评论 5842877986: 通知外部（main.qml）作品已切到位，
        // 可以消费 pendingConflictPath。用 Qt.callLater 确保本轮属性变更
        // 完全生效后再发，避免外部在绑定尚未更新完时消费 pending。
        Qt.callLater(root.projectReady)
    }

    // Issue #757 评论 5818193510 第 5 点：同步冲突侧栏支持。
    // syncBackendRef 由 main.qml 传入（全局 syncBackend），用于监听同步完成信号
    // 并在冲突产生时刷新冲突列表、打开临时侧栏。
    property var syncBackendRef: null
    // Issue #770 评论 5842877986: 当前作品的冲突列表快照（唯一事实源）。
    // refreshConflictList() 唯一负责填充，RightDrawer/SyncConflictPanel 都消费这一份，
    // 不再各自调 list_sync_conflicts 维护第二份缓存。
    property var syncConflicts: []
    // 是否有未解决冲突 — 派生自 syncConflicts，透传给 RightDrawer 控制冲突 tab 显隐。
    readonly property bool hasConflicts: syncConflicts.length > 0
    // Issue #762 评论 5826175490 第 4 点：冲突路径，由外部（main.qml）设置后
    // 打开右侧抽屉并选中对应冲突。
    property string conflictPath: ""

    signal backToProjects()
    signal openSettings()
    // Issue #790 评论 5875963057: 顶栏收口后的同步/搜索入口
    signal requestSync()
    signal requestSearch()
    signal annotationTargetRequested(var target)
    // 右栏内嵌星图显式退出到完整星图页面（壳层先做正文保存屏障再切 route）。
    signal exitToStarmapPageRequested(string starmapId, string title)
    // Issue #770 评论 5842877986: 作品切到位后发出，main.qml 据此消费
    // pendingConflictPath（projectId 匹配才消费），不靠猜 Loader 是否已存在。
    signal projectReady()
    signal chapterLoaded(string projectId, string volumeId, string chapterId)
    signal chapterLoadFailed(string projectId, string volumeId, string chapterId, string reason)

    // Issue #762 评论 5826175490 第 4 点：当外部设置 conflictPath 时，
    // 刷新冲突列表并打开右侧抽屉到冲突 tab，把 conflictPath 透传给 RightDrawer。
    onConflictPathChanged: {
        if (root.conflictPath) {
            root.refreshConflictList();
            if (root.hasConflicts) {
                // Issue #825：工具 rail 按工具 key 表达选中态，没有 tab 下标。
                root.requestToolPaneOpen("conflict", false);
            }
        }
    }

    // Issue #1062 1.3：同步前的正文落盘改为异步续接，成功 / 失败都通过
    // onDone(ok) 回调；失败原因写入 preSyncFlushFailureReason。
    function flushActiveEditorBeforeSync(onDone) {
        var finished = typeof onDone === "function" ? onDone : null
        root.preSyncFlushFailureReason = ""
        if (!editorController.chapterId || !editorController.projectId || !editorController.volumeId) {
            if (finished) finished(true)
            return
        }
        editorController.flushActiveEditorBeforeSync(function(ok) {
            root.preSyncFlushFailureReason = editorController.syncFlushFailureReason || ""
            if (finished) finished(ok === true)
        })
    }

    // ── Issue #829：写作页底部状态栏的数据 ──
    // 全部取自 Core 的写作统计，不在端侧自己算，也不用章节字数顶替：
    //   左段 = 应用会话平均速度，跨作品且包含停笔时间；
    //   中段 = 当前作品的今日纯输入字数 summary.totalHumanTypedChars。
    // 统计按 Core 的 writing event 落盘，所以只在打开 / 切章 / 定时器到点时重拉，
    // 不做逐键刷新——每敲一个字去查一次只会拿到同一个值。
    property var sessionCharsPerHour: null
    property int todayTypedChars: 0
    // 右段：HH:mm。定时器只做格式化，不碰任何业务状态。
    property string clockText: ""
    Timer {
        interval: 30000
        repeat: true
        running: true
        onTriggered: {
            root.updateClockText()
            root.refreshWritingStatusData()
        }
    }

    function updateClockText() {
        var now = new Date()
        var hh = ("0" + now.getHours()).slice(-2)
        var mm = ("0" + now.getMinutes()).slice(-2)
        root.clockText = hh + ":" + mm
    }

    // 一次性刷新状态栏的左段（速度）和中段（今日进度）。
    // Issue #935：同样改为异步请求——计算在 stats worker 串行队列里完成，
    // 结果经 editorBackendRef 的 writing_status_ready / writing_status_failed
    // 信号发回，requestId 过滤迟到结果；UI 线程不再同步扫描事件文件。
    // 中段用 Core 的「今日」汇总，不自己拼「今天是哪一天」：日历日语义
    // 只留在 Core 一处，端侧再拼一份本地日期会在凌晨提前清零。
    // 查询失败保持上一次的值，不清零——Core 拿不到不是"今天写了 0 字"。
    property int statusRequestSerial: 0
    property int pendingStatusRequestId: 0

    // 连续切章只在最后一章停稳后刷新状态栏，避免每次点击都往 stats 队列
    // 塞一次整日汇总查询。
    Timer {
        id: writingStatusRefreshTimer
        interval: 320
        repeat: false
        onTriggered: root.refreshWritingStatusData()
    }

    function scheduleWritingStatusRefresh() {
        writingStatusRefreshTimer.restart()
    }

    function refreshWritingStatusData() {
        var be = root.editorBackendRef
        if (!be || !root.workspaceProjectId) return
        root.statusRequestSerial += 1
        root.pendingStatusRequestId = root.statusRequestSerial
        // 只入队，不在 UI 线程等 result；worker 直接读 Core 已落盘统计生成
        // 「会话平均 + 今日汇总」，不等待前台时间切片积压，也不把旧 pending
        // proof map 当即时数据源（Issue #1075）。
        be.request_writing_status(root.statusRequestSerial, root.workspaceProjectId)
    }

    Connections {
        target: root.editorBackendRef
        // Issue #1072：状态快照改为 JSON 文本，QML 侧解析一次。
        function onWriting_status_ready(requestId, statusJson) {
            if (requestId !== root.pendingStatusRequestId) return
            var status = null
            try {
                status = JSON.parse(statusJson)
            } catch (e) {
                status = null
            }
            if (status && status.sessionPace !== undefined) {
                root.sessionCharsPerHour = status.sessionPace ? (status.sessionPace.charsPerHour ?? null) : null
            }
            if (status && status.today && status.today.totalHumanTypedChars !== undefined) {
                root.todayTypedChars = status.today.totalHumanTypedChars
            }
        }
        function onWriting_status_failed(requestId, message) {
            if (requestId !== root.pendingStatusRequestId) return
            // 保留上一次的值，不清零；只记一笔便于诊断。
            console.warn("writing status refresh failed:", message)
        }
    }

    // 当前选中对象（卷选中优先；否则正文选区；否则当前章节）的引用关系。
    // 只展示 Core 返回的邻居，不修改正文或星图事实。
    readonly property var referenceSelectionRefs: {
        var volumeId = String(sidebarRect.selectedVolumeId || "")
        if (volumeId !== "")
            return [{ kind: "volume", projectId: String(root.workspaceProjectId),
                objectId: volumeId }]
        if (editorController.referenceSelectionRefs.length > 0)
            return editorController.referenceSelectionRefs
        var chapterId = String(editorController.chapterId || "")
        if (chapterId !== "")
            return [{ kind: "chapter", projectId: String(root.workspaceProjectId),
                objectId: chapterId }]
        return []
    }
    readonly property string referenceQuery: JSON.stringify(root.referenceSelectionRefs)
    readonly property var referenceNeighborRefs: referenceNeighborsQuery.rows.map(function(row) {
        return row.reference
    })

    signal chapterNavigationReorderFailed(string messageKey)
    signal createVolumeRequested(string projectId)
    signal createChapterRequested(string projectId, string volumeId)
    signal renameItemRequested(var itemData)
    signal deleteItemRequested(var itemData)

    function requestEditorFocus() {
        Qt.callLater(function() {
            editorViewport.requestEditorFocus();
        });
    }

    // Issue #833 复核：WritingTreeController / treeModel / populateTreeModel
    // 已随 sidebarRect 内容一起搬进 WritingChapterNavigation.qml，这里不再保留。

    EditorController {
        id: editorController
        targetEditorItem: editorViewport.editorItem
        editorViewportRef: editorViewport
        editorBackendRef: root.editorBackendRef
        annotationBackendRef: root.annotationBackendRef
        dt: root.dt
        // Issue #1064：退后台停止纠错周期表，回前台只恢复缓存。
        applicationForeground: root.applicationForeground
        onChapterLoaded: function(projectId, volumeId, chapterId) {
            root.chapterLoaded(projectId, volumeId, chapterId)
        }
        onChapterLoadFailed: function(projectId, volumeId, chapterId, reason) {
            root.chapterLoadFailed(projectId, volumeId, chapterId, reason)
        }
        onAnnotationTargetActivated: function(target) { root.annotationTargetRequested(target) }
        // Issue #709 评论 issue-body-709: 传入 themeController 使
        // logRenderColorProbe 能读取 runtime state。
        themeControllerRef: root.themeController
        // Issue #933: 设置后端显式传入，替代 EditorController 内裸查全局。
        settingsBackendRef: root.settingsBackendRef
        referenceNeighbors: root.referenceNeighborRefs
        // 用户在正文里产生新选区时，卷选区的旧高亮让位给当前正文范围。
        onReferenceSelectionChanged: function(references) {
            if (references.length > 0)
                sidebarRect.selectedVolumeId = ""
        }
        onEmptySaveBlocked: function(msg) {
            emptySaveDialogText.text = msg;
            emptySaveDialog.open();
        }
        onChapterSaveConflict: function(msg) {
            if (root.editorBackendRef)
                root.editorBackendRef.save_status = msg;
        }
    }

    ChapterLinksDialog {
        id: chapterLinksDialog
        dt: root.dt
        annotationBackendRef: root.annotationBackendRef
        searchBackendRef: root.searchBackendRef
        onLinkRecordsChanged: editorController.refreshChapterAnnotations()
        onTargetRequested: function(target) {
            root.flushActiveEditorBeforeSync(function(ok) {
                chapterLinksDialog.navigating = false
                if (!chapterLinksDialog.visible) return
                if (!ok) {
                    chapterLinksDialog.errorText = root.preSyncFlushFailureReason
                        || qsTr("当前章节尚未保存")
                    return
                }
                chapterLinksDialog.close()
                root.annotationTargetRequested(target)
            })
        }
    }

    MotionDialog {
        id: emptySaveDialog
        modal: true
        width: 360
        height: 180
        anchors.centerIn: parent
        header: null

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.largeSpacing
            Kirigami.Heading {
                level: 4
                text: qsTr("保存被阻止")
            }
            Label {
                id: emptySaveDialogText
                Layout.fillWidth: true
                text: qsTr("空内容保存被阻止，请输入内容后重试")
                color: Kirigami.Theme.textColor
                wrapMode: Text.Wrap
            }
            Button {
                text: qsTr("确定")
                highlighted: true
                Layout.alignment: Qt.AlignRight
                onClicked: emptySaveDialog.close()
            }
        }
    }

    ProofReplayDialog {
        id: proofReplayDialog
        editorBackendRef: root.editorBackendRef
        settingsBackendRef: root.settingsBackendRef
        syncBackendRef: root.syncBackendRef
        dt: root.dt
    }

    Connections {
        target: editorViewport
        // Issue #1047：光标移动/滚动停止后的节流快照，写入本机阅读书签。
        // 身份来自信号（计时器启动时的章节），不能回读当前 chapterId：计时器
        // 可能属于上一章并在切章后才触发。
        function onViewStateChanged(state, projectId, chapterId) {
            if (!projectId || !chapterId)
                return
            root.saveChapterViewState(projectId, chapterId, state)
        }
    }

    // Issue #1062 1.3：离开作品 / 切路由前把最新正文 force 写进可恢复草稿。
    // 路由切换不等待 durable 保存，草稿是最后一道可恢复保障。
    function flushActiveChapterDraft() {
        if (!editorController.chapterId)
            return false
        return editorController.flushActiveChapterDraftNow()
    }

    // ── Issue #1062 1.3：项目进入时先恢复未提交草稿，再打开首个章节 ──
    // restore_project_chapter_drafts 返回待处理数量，0 表示无需等待；
    // 否则每 100ms 轮询 chapter_draft_restore_status().pending 直到结束。
    property string draftRestoreProjectId: ""
    property var draftRestoreCallback: null
    // Issue #1062 评论 7194373427 第 1 项：本次恢复中搬进独立归档区、不再
    // 参与编辑器新会话的保留草稿章节 id。
    property var draftKeptChapters: []
    // Issue #1062 评论 7195690539 第 1 项：恢复结果是按章契约。
    // `draftBlockedChapters` 的原目录仍在可写槽位（归档失败/重试冲突），
    // 打开这些章节会覆写未能隔离的旧事务，必须在载入正文前拒绝；
    // `draftRetryChapters` 已在独立槽位登记自动重试，可以安全新写。
    property var draftBlockedChapters: []
    property var draftRetryChapters: []
    // 这些按章结论只对本次恢复的作品有效；换作品后不能拿旧章节 id 误拦。
    property string draftRestoreStateProjectId: ""

    // Issue #1062 评论 #7214283385 第 3 项：扫描不完整的发现结果不是
    // “没有草稿”。项目级恢复保持未决，按退避重跑完整恢复；只有一次完整
    // 扫描确认后才允许进入编辑。
    property int draftRestoreRetryDelay: 1500
    Timer {
        id: draftRestoreRetryTimer
        interval: root.draftRestoreRetryDelay
        repeat: false
        onTriggered: {
            if (!root.draftRestoreProjectId) return
            root.ensureProjectDraftsRestored(root.draftRestoreProjectId,
                                             root.draftRestoreCallback)
        }
    }

    Timer {
        id: draftRestorePollTimer
        interval: 100
        repeat: true
        running: false
        onTriggered: root.pollProjectDraftRestore()
    }

    function logWriterWarning(event, message) {
        if (!root.editorBackendRef || !root.editorBackendRef.log_qml)
            return
        root.editorBackendRef.log_qml("warn", "editor", event, message)
    }

    function ensureProjectDraftsRestored(pId, onReady) {
        var ready = typeof onReady === "function" ? onReady : null
        var pendingCount = 0
        if (pId && root.editorBackendRef && root.editorBackendRef.restore_project_chapter_drafts) {
            try {
                pendingCount = Number(root.editorBackendRef.restore_project_chapter_drafts(pId) || 0)
            } catch (e) {
                pendingCount = 0
                root.logWriterWarning("chapter_draft_restore_request_failed", String(e))
            }
        }
        if (!pId || pendingCount <= 0 || !root.editorBackendRef
                || !root.editorBackendRef.chapter_draft_restore_status) {
            if (ready) ready()
            return
        }
        draftRestorePollTimer.stop()
        root.draftRestoreProjectId = pId
        root.draftRestoreCallback = ready
        draftRestorePollTimer.start()
    }

    function pollProjectDraftRestore() {
        var pId = root.draftRestoreProjectId
        if (!pId) {
            root.finishProjectDraftRestore(null)
            return
        }
        var status = null
        try {
            status = root.editorBackendRef.chapter_draft_restore_status(pId)
        } catch (e) {
            root.logWriterWarning("chapter_draft_restore_status_failed", String(e))
        }
        if (status && status.pending === true) return
        root.finishProjectDraftRestore(status)
    }

    function finishProjectDraftRestore(status) {
        draftRestorePollTimer.stop()
        var ready = root.draftRestoreCallback
        var restoredProjectId = root.draftRestoreProjectId
        root.draftRestoreCallback = null
        root.draftRestoreProjectId = ""
        // Issue #1062 评论 7195690539 第 1 项：恢复结果按章收口。
        // - kept/archived：旧草稿已搬进独立归档区，本章可以安全新写；
        // - retry：旧事务在独立槽位等待下次自动重试，新会话写新槽；
        // - blocked：归档失败/新会话冲突，原目录仍可能被覆写，该章必须阻断。
        var keptChapters = (status && status.keptChapters) ? status.keptChapters : []
        var archivedChapters = (status && status.archivedChapters) ? status.archivedChapters : []
        var retryChapters = (status && status.retryChapters) ? status.retryChapters : []
        var blockedChapters = (status && status.blockedChapters) ? status.blockedChapters : []
        root.draftKeptChapters = keptChapters
        root.draftRetryChapters = retryChapters
        root.draftBlockedChapters = blockedChapters
        root.draftRestoreStateProjectId = restoredProjectId
        if (keptChapters.length > 0 && root.editorBackendRef)
            root.editorBackendRef.save_status = qsTr("部分未提交草稿已归档保留；本章编辑将从已保存正文开始")
        if (keptChapters.length > 0) {
            console.warn("chapter drafts archived (kept originals readable, new session uses a fresh slot): "
                         + keptChapters.join(", "))
            console.log("draft.kept", JSON.stringify(keptChapters))
        }
        if (retryChapters.length > 0)
            console.log("draft.retry", JSON.stringify(retryChapters))
        if (blockedChapters.length > 0) {
            console.warn("chapter drafts could not be archived; chapters are blocked: "
                         + blockedChapters.join(", "))
            if (root.editorBackendRef)
                root.editorBackendRef.save_status = qsTr("部分章节的未提交草稿未能隔离，已阻止打开这些章节，请查看日志与保留目录")
        }
        if (status) {
            var restored = Number(status.restored || 0)
            var failed = Number(status.failed || 0)
            var kept = Number(status.kept || 0)
            // Issue #1062 评论 #7213634487 第 B 项：pending=false 只代表本轮
            // 结束；磁盘上可能仍有未决草稿等待下次入口，不能当成全部恢复完。
            var remaining = Number(status.remaining || 0)
            var deferred = Number(status.deferred || 0)
            var conflicted = Number(status.conflicted || 0)
            console.info("chapter draft restore finished: restored=" + restored
                         + ", failed=" + failed + ", kept=" + kept
                         + ", archived=" + archivedChapters.length
                         + ", retry=" + retryChapters.length
                         + ", blocked=" + blockedChapters.length
                         + ", remaining=" + remaining + ", deferred=" + deferred
                         + ", conflicted=" + conflicted)
            if (remaining > 0 || deferred > 0 || conflicted > 0) {
                root.logWriterWarning("chapter_draft_restore_incomplete",
                    "remaining=" + remaining + ", deferred=" + deferred
                    + ", conflicted=" + conflicted)
                if (root.editorBackendRef)
                    root.editorBackendRef.save_status = qsTr("仍有未提交草稿待恢复；本次只处理完当前可恢复的一部分")
            }
            if (failed > 0) {
                root.logWriterWarning("chapter_draft_restore_failed",
                    "restored=" + restored + ", failed=" + failed + ", kept=" + kept
                    + ", message=" + String(status.message || ""))
            }
        }
        if (status && status.scanIncomplete === true) {
            root.logWriterWarning("chapter_draft_restore_scan_incomplete",
                "draft discovery incomplete; project recovery stays unresolved: "
                + String(status.message || ""))
            if (root.editorBackendRef)
                root.editorBackendRef.save_status = qsTr("草稿扫描不完整，正在重试完整恢复；完成前不会打开章节")
            root.draftRestoreProjectId = restoredProjectId
            root.draftRestoreCallback = ready
            root.logWriterWarning("chapter_draft_restore_rescan",
                "retry in " + root.draftRestoreRetryDelay + "ms")
            draftRestoreRetryTimer.interval = root.draftRestoreRetryDelay
            root.draftRestoreRetryDelay = Math.min(root.draftRestoreRetryDelay * 2, 30000)
            draftRestoreRetryTimer.start()
            return
        }
        root.draftRestoreRetryDelay = 1500
        if (ready) ready()
    }

    // Loader 卸载/切路由/关闭作品是最后一个收口点；只用缓存快照，
    // 不访问可能已销毁的编辑器 Item。
    Component.onDestruction: {
        try {
            if (root.lastViewProjectId && root.lastViewChapterId && root.lastViewState)
                root.saveChapterViewState(root.lastViewProjectId,
                                          root.lastViewChapterId,
                                          root.lastViewState)
        } catch (e) {
            // 卸载阶段后端可能已不可用；节流保存已覆盖绝大多数情况。
        }
        // Issue #1062 1.3：编辑器销毁前把缓存里的最新正文 force 写进草稿。
        try {
            if (editorController)
                editorController.flushCachedDraftBeforeUnload()
        } catch (e) {
            console.warn("chapter draft flush on destruction failed:", e)
        }
    }

    // Issue #833 复核：onTreeChanged -> populateTreeModel() 已删，
    // treeModel 现在由 WritingChapterNavigation 内部维护。
    Component.onCompleted: {
        // Issue #1014：栏宽已由注入的 DesktopLayoutState 统一恢复，这里不再直接
        // 读写 settingsBackend 的旧栏宽字段。
        // Issue #829：启动时先起状态栏的时钟。
        root.updateClockText()
        // Issue #829：状态栏左段（写作速度）也来自 Core 统计，起步就拉一次。
        root.refreshWritingStatusData()

        var sel = (root.appState && root.appState.selected)
                ? root.appState.selected : null

        // Issue #1047：先恢复“这部作品上次打开的章节”，再回退到全局选中章节。
        // 全局 appState.selected 只记录最后一次导航，跨作品打开时会指向别的作品。
        var initialProjectId = String(root.workspaceProjectId || "")
                || (sel ? String(sel.projectId || "") : "")
        // Issue #1062 1.3：先等未提交草稿恢复完成，再加载章节正文；
        // 否则会先读到旧正文，随后被重放的草稿覆盖。
        root.ensureProjectDraftsRestored(initialProjectId, function() {
            root.openInitialWorkspaceChapter(sel, initialProjectId)
            root.requestEditorFocus()
            // Issue #762 评论 5826175490 第 3 点：打开作品时立即刷新冲突，不等同步结束
            root.refreshConflictList()
            // Issue #829：打开作品后拉一次今日统计，供底部状态栏显示。
            root.refreshWritingStatusData()
        })
    }

    function openInitialWorkspaceChapter(sel, initialProjectId) {
        var savedChapter = root.readProjectLastChapter(initialProjectId)
        function openAndReveal(pId, vId, cId) {
            return root.openChapter(pId, vId, cId, "", function(ok) {
                if (ok && editorController.projectId === pId && editorController.chapterId === cId)
                    sidebarRect.revealRestoredChapter(cId)
            })
        }

        var opened = false
        if (savedChapter && savedChapter.volumeId && savedChapter.chapterId) {
            opened = openAndReveal(initialProjectId, savedChapter.volumeId,
                                   savedChapter.chapterId)
        }
        if (!opened
                && sel
                && sel.projectId === root.workspaceProjectId
                && sel.chapterId) {
            opened = openAndReveal(sel.projectId, sel.volumeId || "", sel.chapterId)
        }
        if (!opened)
            editorController.clearActiveChapter()
    }

    // ── Issue #1047：作品/章节阅读位置书签（本机 UI 状态，不进正文与同步） ──
    // 缓存最近一次视口快照：Loader 卸载时 editorViewport 可能已不可访问，
    // 只有这些纯值还能安全交给后端落盘。
    property string lastViewProjectId: ""
    property string lastViewChapterId: ""
    property var lastViewState: null

    function readProjectLastChapter(pId) {
        if (!pId || !root.workspaceBackendRef)
            return null
        var raw = JSON.parse(root.workspaceBackendRef.get_project_last_chapter(pId))
        if (!raw || raw.found !== true || !String(raw.chapterId || ""))
            return null
        return {
            projectId: pId,
            volumeId: String(raw.volumeId || ""),
            chapterId: String(raw.chapterId || "")
        }
    }

    function rememberProjectChapter(pId, vId, cId) {
        if (!pId || !cId || !root.workspaceBackendRef)
            return
        var raw = JSON.parse(root.workspaceBackendRef.save_project_last_chapter(pId, vId || "", cId))
        if (raw && raw.success !== true)
            console.warn("save_project_last_chapter failed:", String(raw.rawError || ""))
    }

    function saveChapterViewState(pId, cId, state) {
        if (!pId || !cId || !state || !root.workspaceBackendRef)
            return
        root.lastViewProjectId = pId
        root.lastViewChapterId = cId
        root.lastViewState = state
        var raw = JSON.parse(root.workspaceBackendRef.save_chapter_view_state(
                    pId, cId,
                    Math.max(0, Math.floor(Number(state.cursorCharIndex || 0))),
                    Math.max(0, Number(state.scrollY || 0))))
        if (raw && raw.success !== true)
            console.warn("save_chapter_view_state failed:", String(raw.rawError || ""))
    }

    // 立即保存当前章节视口快照；切章、离开路由、关闭窗口时调用。
    function saveActiveViewState() {
        if (!editorController.projectId || !editorController.chapterId)
            return
        // Issue #1047 复审：恢复未完成时保存“待恢复目标书签”，不能用恢复中途
        // 的临时 contentY/暂存光标覆盖原书签。
        root.saveChapterViewState(editorController.projectId,
                                  editorController.chapterId,
                                  editorViewport.captureEffectiveViewState())
    }

    // Issue #1051 复审：跨卷移动的完整顺序是“保存正在编辑的正文 -> Core 原子
    // 移动 -> 迁移编辑器卷身份”。保存失败时拒绝移动，避免磁盘旧正文被搬走、
    // 内存新编辑丢失。
    // Issue #1062 1.3：保存改为异步续接。返回值只表示“移动已发起”，最终
    // 结果通过 onMoved(ok) 通知；失败时写入 save_status 供 UI 呈现。
    function requestChapterMove(pId, sourceVolumeId, targetVolumeId, cId, targetIndex, onMoved) {
        var finished = typeof onMoved === "function" ? onMoved : null
        if (!root.projectBackendRef || !pId || !sourceVolumeId || !targetVolumeId || !cId) {
            if (finished) finished(false)
            return false
        }
        var movingActiveChapter = editorController.projectId === pId
                && editorController.chapterId === cId
        if (!movingActiveChapter) {
            var movedDirectly = root.completeChapterMove(pId, sourceVolumeId,
                targetVolumeId, cId, targetIndex, false)
            if (finished) finished(movedDirectly)
            return movedDirectly
        }
        var requestId = editorController.saveCurrentChapter(function(saved) {
            if (saved !== true) {
                if (root.editorBackendRef)
                    root.editorBackendRef.save_status = qsTr("当前章节尚未成功保存，已阻止移动")
                if (finished) finished(false)
                return
            }
            var moved = root.completeChapterMove(pId, sourceVolumeId,
                targetVolumeId, cId, targetIndex, true)
            if (finished) finished(moved)
        })
        // saveCurrentChapter 的 onDone 一定回调一次（立即失败会延后），
        // 这里只表达“已发起”。
        return requestId > 0
    }

    // Core 原子移动 + 编辑器卷身份迁移。只有文件事务已提交（data.moved === true）
    // 才迁移身份；history 未补记不算移动失败，journal 会在下次启动补齐。
    function completeChapterMove(pId, sourceVolumeId, targetVolumeId, cId,
                                 targetIndex, movingActiveChapter) {
        var moved = JSON.parse(root.projectBackendRef.move_chapter_to_volume(
                    pId, sourceVolumeId, targetVolumeId, cId, targetIndex))
        var outcome = (moved && moved.data) ? moved.data : null
        if (!moved || moved.success !== true || !outcome || outcome.moved !== true)
            return false
        if (outcome.historyPending === true)
            console.warn("chapter move history pending, journal:",
                         String(outcome.journalToken || ""))
        if (movingActiveChapter && editorController.projectId === pId
                && editorController.volumeId === sourceVolumeId
                && editorController.chapterId === cId) {
            editorController.volumeId = targetVolumeId
            // 同步编辑器文档身份，避免保存快照校验因旧卷 ID 拒绝落盘。
            if (editorController.rebindEditorVolume)
                editorController.rebindEditorVolume(pId, targetVolumeId, cId)
            if (root.workspaceBackendRef)
                root.workspaceBackendRef.save_project_last_chapter(
                            pId, targetVolumeId, cId)
        }
        return true
    }

    // Issue #1062 1.3：打开章节支持“先保存当前章节再打开”。
    // onOpened(ok, result) 可选：立即打开 / 保存回执后续开都会恰好回调一次。
    // 返回值只表示“已发起或已打开”，最终失败通过 onOpened(false) 通知。
    function revealAnnotationVolume(volumeId) {
        root.setPaneCollapsed("left", false)
        return sidebarRect.revealVolume(volumeId)
    }

    function openChapter(pId, vId, cId, cTitle, onOpened) {
        var notify = typeof onOpened === "function" ? onOpened : null
        if (!pId || !vId || !cId) {
            if (notify) notify(false, null)
            return false
        }
        // Issue #1062 评论 7195690539 第 1 项：归档失败时旧目录仍在可写槽位，
        // 打开该章会让新会话覆写未能隔离的草稿。按章节身份阻断，其他章节正常。
        if (root.draftRestoreStateProjectId === pId
                && root.draftBlockedChapters.indexOf(cId) >= 0) {
            if (root.editorBackendRef)
                root.editorBackendRef.save_status = qsTr("该章节有未能隔离的未提交草稿，已阻止打开以免覆盖；请查看日志与保留目录")
            root.logWriterWarning("chapter_draft_restore_blocked_chapter",
                                  "chapter=" + cId + ", project=" + pId)
            if (notify) notify(false, null)
            return false
        }
        // Prevent re-opening the same chapter (anti-loop guard)
        if (editorController.projectId === pId &&
            editorController.volumeId === vId &&
            editorController.chapterId === cId &&
            !editorController.isLoadingChapter) {
            if (root.pendingChapterId === cId) root.pendingChapterId = "";
            if (notify) notify(true, null)
            return true
        }

        // Issue #1047：载入新章节前先保存旧章节的位置，避免切章吞掉书签；
        // 同时取消上一章尚未完成的延迟恢复，一个章节身份只允许一个待完成恢复。
        // 点击发生时先提交高亮；连续点击由 Rust 后端队列只保留最新目标。
        root.pendingChapterId = cId
        root.saveActiveViewState()
        // Issue #1047 复审：旧章的节流计时器不能跨章保存；先停掉，再取消
        // 尚未完成的恢复。即时保存已用有效快照完成，不会丢 A 的书签。
        editorViewport.flushOrCancelViewStateNotify()
        editorViewport.cancelViewStateRestore()
        editorViewport.snapNextCursorUpdate()
        // 状态只在正文真正载入后提交；后端需要先保存当前章时，
        // 保存成功并读到最新章后才回到成功分支。
        var handled = false
        var result = editorController.loadChapterContentWithIds(pId, vId, cId,
            function(loaded) {
                handled = true
                if (!loaded) {
                    // 被更新点击接替的旧请求失败时加载屏障仍在，保留最新目标高亮。
                    if (!editorController.isLoadingChapter
                            && root.pendingChapterId === cId)
                        root.pendingChapterId = ""
                    if (notify) notify(false, null)
                    return
                }
                root.completeChapterOpen(pId, vId, cId, cTitle, loaded)
                if (root.pendingChapterId === cId) root.pendingChapterId = ""
                if (notify) notify(true, loaded)
            })
        if (handled) return result ? true : false
        // 保存回执后才会真正打开；本轮先表达“已发起”。
        if (result && result.queued === true) return true
        if (root.pendingChapterId === cId) root.pendingChapterId = ""
        if (notify) notify(false, null)
        return false
    }

    // 章节正文载入后的身份提交 / 书签恢复 / 成功信号收口。
    function completeChapterOpen(pId, vId, cId, cTitle, result) {
        var d = result.data || {};
        if (root.pendingChapterId === cId) root.pendingChapterId = "";
        editorController.projectId = d.projectId || pId;
        editorController.volumeId = d.volumeId || vId;
        editorController.chapterId = d.chapterId || cId;
        editorController.chapterTitle = d.title || cTitle || "";
        editorViewport.snapNextCursorUpdate();
        // Issue #1047 复审：书签恢复绑定到当前章节身份，定时器执行前复核；
        // 同时清掉旧章可能残留的节流通知计时器。
        editorViewport.beginViewIdentity(editorController.projectId,
                                         editorController.chapterId)
        // Issue #1047：恢复该章节上次的阅读位置；没有记录才回顶部。
        // 旧行为是切章后无条件 resetScroll()，会丢掉每章独立书签。
        var savedView = root.workspaceBackendRef
                ? JSON.parse(root.workspaceBackendRef.get_chapter_view_state(
                      editorController.projectId, editorController.chapterId))
                : null
        if (savedView && savedView.found === true) {
            editorViewport.restoreViewState({
                cursorCharIndex: Number(savedView.cursorCharIndex || 0),
                scrollY: Number(savedView.scrollY || 0)
            })
        } else {
            editorViewport.resetScroll()
        }
        if (root.projectBackendRef)
            root.projectBackendRef.select_chapter(pId, vId, cId)
        // Issue #1047：成功选中章节后更新这部作品自己的“上次章节”。
        root.rememberProjectChapter(editorController.projectId,
                                    editorController.volumeId,
                                    editorController.chapterId)
        root.requestEditorFocus();
        // Issue #829：切章后重拉今日统计（统计按 writing event 落盘，
        // 切章是天然的刷新点，不必逐键去查）；连续切章合并到最后一章停稳后。
        root.scheduleWritingStatusRefresh();
        // Issue #982 第三轮复核：身份、选中状态、视口和统计都提交完成后，
        // 才宣布章节加载成功。搜索定位回调此时重入 requestSearchReveal(),
        // 章节 ID 已一致，只会选中/滚动，不会再次打开同一章。
        root.chapterLoaded(pId, vId, cId);
        // 标注/纠错刷新由 EditorController 在切章稳定计时器里统一触发。
        return true
    }

    // Issue #982：从全局搜索结果定位到当前作品的章节正文。需要时先打开章节，
    // 再把 Core 给出的原始 UTF-8 字节范围交给编辑器选中、滚动并高亮。
    function requestSearchReveal(pId, vId, cId, startByte, endByte, selectText) {
        if (!pId || !vId || !cId) return false;
        if (editorController.projectId !== pId
                || editorController.volumeId !== vId
                || editorController.chapterId !== cId) {
            root.openChapter(pId, vId, cId, "");
        }
        if (editorController.projectId !== pId
                || editorController.volumeId !== vId
                || editorController.chapterId !== cId
                || editorController.isLoadingChapter) {
            return false;
        }
        if (selectText === false) return true;
        // Issue #1047：搜索命中位置优先。取消章节书签的延迟滚动恢复，
        // 否则 settle 计时器会把视口拉回书签，覆盖搜索结果定位。
        editorViewport.cancelViewStateRestore();
        return editorController.revealSearchRange(startByte, endByte);
    }

    // Issue #754 评论 5815901258: 外部内容变更（如同步）后的编辑器收口。
    // 以权威 appState.selected 为准：选中章节存在则 reload/打开，不存在则清空编辑器，
    // 避免同步删除当前章节/分卷/作品后编辑器仍残留已删除正文。
    function reconcileActiveChapter(selected, chapterChanges) {
        if (!selected || !selected.chapterId) {
            var removedRead = editorController.readEditorPlainText();
            var removedText = removedRead ? String(removedRead.text || "") : "";
            if (editorController.chapterId
                    && removedText !== editorController.lastSavedEditorText) {
                editorController.chapterSaveConflict(
                    qsTr("当前章节已被删除，未保存的编辑已保留。"));
                return;
            }
            editorController.clearActiveChapter();
            return;
        }

        if (editorController.projectId !== selected.projectId
                || editorController.volumeId !== selected.volumeId
                || editorController.chapterId !== selected.chapterId) {
            openChapter(
                selected.projectId || "",
                selected.volumeId || "",
                selected.chapterId || "",
                ""
            );
            return;
        }

        // Issue #1059：同章只在 Core 给出该章的 change receipt 且本地没有未保存
        // 编辑时重载；没有 receipt（旧同步结果）才退化为版本探针。
        var changes = chapterChanges || [];
        for (var i = 0; i < changes.length; ++i) {
            var receipt = changes[i];
            if (receipt && receipt.projectId === selected.projectId
                    && receipt.volumeId === selected.volumeId
                    && receipt.chapterId === selected.chapterId) {
                editorController.reconcileChapterVersion(receipt);
                return;
            }
        }
        if (changes.length === 0)
            editorController.reconcileActiveChapterVersion();
    }

    color: Kirigami.Theme.backgroundColor

    // Issue #977：顶栏已上移到 main.qml 的 DesktopTopBar。本页只负责顶栏以下的
    // 写作主体：「章节导航 | 正文 | 右侧可收起工具容器（工具内容 + 56vp rail）」。
    // 章节栏独立停靠；SplitView 仅在正文与右侧工具容器之间处理拖动。
    RowLayout {
        anchors.fill: parent
        spacing: 0

            // 章节栏宿主：宽度随 sidebarRevealWidth 过渡，内容在收起时被裁掉。
            Item {
                id: sidebarHost
                visible: root.sidebarRevealWidth > 0.5
                Layout.preferredWidth: root.sidebarRevealWidth
                Layout.minimumWidth: root.sidebarRevealWidth
                Layout.maximumWidth: root.sidebarRevealWidth
                Layout.fillHeight: true
                clip: true
                onWidthChanged: root.reportRenderedPane("left", sidebarHost)
                onVisibleChanged: root.reportRenderedPane("left", sidebarHost)

                WritingChapterNavigation {
                    id: sidebarRect
                    anchors.fill: parent

                    dt: root.dt
                    tree: root.tree
                    workspaceProjectId: root.workspaceProjectId
                    workspaceProjectTitle: root.workspaceProjectTitle
                    currentChapterId: editorController.chapterId
                    pendingChapterId: root.pendingChapterId
                    referenceNeighbors: root.referenceNeighborRefs
                    // Issue #1051：左树拖动排序/跨卷移动通过 ProjectBackend 落盘。
                    projectBackendRef: root.projectBackendRef

                    onOpenChapter: function(pId, vId, cId, cTitle) {
                        root.openChapter(pId, vId, cId, cTitle)
                    }
                    // Issue #1051 复审：跨卷移动先落盘当前正文，再交给 Core 移动；
                    // 成功后只迁移编辑器卷身份，不重新载入正文。
                    onChapterMoveRequested: function(pId, sourceVolumeId,
                                                     targetVolumeId, cId, targetIndex) {
                        root.requestChapterMove(pId, sourceVolumeId, targetVolumeId,
                                                cId, targetIndex)
                    }
                    onReorderFailed: function(messageKey) {
                        root.chapterNavigationReorderFailed(messageKey)
                    }
                    onCreateVolumeRequested: function(pId) {
                        root.createVolumeRequested(pId)
                    }
                    onCreateChapterRequested: function(pId, vId) {
                        root.createChapterRequested(pId, vId)
                    }
                    // 右键菜单可以在不切换编辑器章节的情况下回放目标章。
                    onChapterReplayRequested: function(chapterId) {
                        proofReplayDialog.openForChapter(chapterId)
                    }
                    onChapterLinksRequested: function(pId, cId, title) {
                        chapterLinksDialog.openForChapter(pId, cId, title)
                    }
                    onRenameItemRequested: function(itemData) {
                        root.renameItemRequested(itemData)
                    }
                    onDeleteItemRequested: function(itemData) {
                        root.deleteItemRequested(itemData)
                    }
                }
            }

            Item {
                id: chapterDivider
                visible: sidebarHost.visible
                Layout.preferredWidth: root.splitHandleWidth
                Layout.fillHeight: true

                Kirigami.Separator {
                    anchors.centerIn: parent
                    width: 1
                    height: parent.height
                }
            }

            SplitView {
                id: paneSplitView
                Layout.fillWidth: true
                Layout.fillHeight: true
                orientation: Qt.Horizontal
                property real resizeStartRightWidth: 0

                // Issue #922：原生分隔线。纯视觉 Rectangle，不手工放 MouseArea /
                // DragHandler（Qt 文档指出会与原生分割器输入冲突）。
                handle: Rectangle {
                    id: handleDelegate
                    // 工具面板收起时右栏固定为工具轨宽度，SplitView 无法拖动；
                    // 分隔条不再接收命中，也不显示选中/悬停高亮。
                    readonly property bool resizable: root.drawerOpen
                    implicitWidth: root.splitHandleWidth
                    enabled: handleDelegate.resizable
                    // Issue #922 复核：原生分隔线命中区只有 6vp，高 DPI 上易点空。
                    // 用 containmentMask 把命中范围扩到 14vp（左右各多 4vp），
                    // 不重叠加鼠标拦截，也不动视觉宽度。
                    containmentMask: Item {
                        x: (handleDelegate.width - width) / 2
                        width: handleDelegate.resizable ? 14 : 0
                        height: paneSplitView.height
                    }
                    color: handleDelegate.resizable
                           ? (SplitHandle.pressed
                              ? Kirigami.Theme.highlightColor
                              : (SplitHandle.hovered
                                 ? Kirigami.Theme.focusColor
                                 : "transparent"))
                           : "transparent"
                    Kirigami.Separator {
                        // 可视线：1vp 竖线，居中。命中区由整个 handle 承担。
                        anchors.centerIn: parent
                        width: 1
                        height: parent.height
                    }
                }

                // 拖动结束（用户松手）才持久化一次，不在每一帧写 JSON。
                // Issue #1014：只保存实际被拖动的那一侧；普通布局重算不落盘。
                onResizingChanged: {
                    if (paneSplitView.resizing) {
                        paneSplitView.resizeStartRightWidth = rightPaneContainer.width
                        return
                    }
                    if (!root.layoutState)
                        return
                    var rightChanged = Math.abs(rightPaneContainer.width
                                                - paneSplitView.resizeStartRightWidth) > 0.5
                    if (rightChanged && root.drawerOpen) {
                        // 拖拽宽度已由 SplitView 生效，跳过过渡避免松手瞬间回弹。
                        root.rightPaneSnapWidth = true
                        root.layoutState.setDraggedRightWidth(
                            root.pageKey,
                            rightPaneContainer.width
                                + (rightPaneContainer.railShown ? 0 : root.toolRailWidth))
                        Qt.callLater(function() { root.rightPaneSnapWidth = false })
                    }
                }

                // Middle Area: Toolbar + Editor
                ColumnLayout {
                    // 正文列吃满剩余宽度；工具轨和正文优先保留。
                    SplitView.fillWidth: true
                    SplitView.minimumWidth: root.editorMinWidth
                    spacing: 0

                // Editor Container Area
                Rectangle {
                    id: editorAreaRect
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    // 正文列底色跟随纸面色：浅色主题下 Kirigami.Theme.backgroundColor
                    // 比 dt.editorBackground 更亮，纸面 topMargin 会露出一条通宽白缝。
                    color: root.dt.editorBackground

                    // Issue #1014：原正文区顶部居中的折叠钮已移除。顶栏折叠由
                    // main.qml 的 WindowShell 统一处理；章节树的展开/收起仍由
                    // 左侧贴边把手 leftPaneHandle 负责。

                    // Centered paper container
                    Item {
                        anchors.fill: parent
                        anchors.leftMargin: Kirigami.Units.smallSpacing
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        // 正文视口顶边与顶栏底线齐平；保留 topMargin 会在顶栏与
                        // 正文裁剪线之间露出一条通宽浅色带，字消失的位置也会低一截。
                        anchors.topMargin: 0
                        anchors.bottomMargin: Kirigami.Units.smallSpacing

                        // Paper background 跟随正文列的可用宽度。
                        // 编辑区组件（SujianEditorItem）跟随 paperBg 宽度；
                        // 编辑器交互由 EditorController + SujianEditorItem 直接管理。
                        ChapterFindBar {
                            id: chapterFind
                            anchors.top: parent.top
                            width: parent.width
                            editor: editorViewport.editorItem
                            chapterIdentity: editorController.editorDocumentIdentity()
                            ready: editorController.chapterId !== ""
                                && !editorController.saveGuardActive()
                                && chapterIdentity === editorController.loadedEditorDocumentIdentity()
                            onRevealRequested: editorViewport.scrollCurrentCaretIntoView()
                            onClosed: editorViewport.requestEditorFocus()
                        }

                        Rectangle {
                            id: paperBg
                            anchors.top: chapterFind.visible ? chapterFind.bottom : parent.top
                            anchors.bottom: parent.bottom
                            width: parent.width
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: dt.editorBackground
                            radius: Kirigami.Units.cornerRadius
                        }

                        // Issue #833：删除 paperBg 左右两个拖拽改宽 MouseArea。
                        // 正文宽度属于 Editor 列布局，paperBg 直接跟随可用宽度。

                        EditorViewport {
                            id: editorViewport
                            anchors.fill: paperBg
                            dt: root.dt
                            settingsBackendRef: root.settingsBackendRef
                            searchBackendRef: root.searchBackendRef
                            editorControllerRef: editorController
                            onExplicitClearRequested: editorController.markPotentialExplicitClear()
                        }

                    }

                    // Empty state：统一用 Kirigami.PlaceholderMessage（Breeze 空态样式），
                    // 不再自绘「0.4 透明禁用色图标 + 禁用色文字」。
                    Kirigami.PlaceholderMessage {
                        anchors.centerIn: parent
                        width: Math.min(parent.width - Kirigami.Units.gridUnit * 2,
                                        Kirigami.Units.gridUnit * 22)
                        visible: !editorController.chapterId
                        icon.name: "document-open"
                        text: qsTr("请选择或新建章节")
                    }

                }

                // Issue #829：底部状态栏。挂在中间 Editor 这一列的末尾，
                // 所以它只横贯「章节树右缘 ~ 右侧工具容器左缘」，和手稿一致——
                // 左树 / 右侧工具容器都不参与这条带子。
                // 硬约束 6：只放字数 / 进度 / 时间 / 本章字数，不放任何导航。
                WritingStatusBar {
                    id: writingStatusBar
                    Layout.fillWidth: true
                    Layout.preferredHeight: implicitHeight
                    dt: root.dt
                    sessionCharsPerHour: root.sessionCharsPerHour
                    progressCurrent: root.todayTypedChars
                    projectId: root.workspaceProjectId
                    workspaceBackendRef: root.workspaceBackendRef
                    clockText: root.clockText
                    chapterWordCount: editorController.chapterWordCount
                    chapterOpen: editorController.chapterId !== ""
                }
            }

            // 工具内容与工具轨装在同一个右侧容器里，但各自可独立显隐：
            // 缩回工具轨只收起轨道本身，已经展开的工具内容面板继续留在屏幕上。
            Rectangle {
                id: rightPaneContainer
                readonly property bool railShown: root.toolRailShown
                readonly property bool contentShown: root.drawerOpen
                // 收起动画期间继续保留工具内容，避免只剩空容器滑出。
                readonly property bool contentRetained:
                    contentShown
                    || root.rightPaneRevealWidth
                       > (railShown ? root.toolRailWidth : 0) + 0.5
                readonly property real targetMinWidth:
                    (contentShown ? root.toolPaneContentMinWidth : 0)
                    + (railShown ? root.toolRailWidth : 0)
                readonly property real targetMaxWidth:
                    contentShown ? root.toolPaneMaxWidth
                                 : (railShown ? root.toolRailWidth : 0)
                visible: railShown || contentShown || root.rightPaneRevealWidth > 0.5
                // 过渡过程中最小/最大宽度跟随 revealWidth，防止 SplitView 首帧钳到目标值。
                SplitView.minimumWidth: Math.min(root.rightPaneRevealWidth,
                                                 rightPaneContainer.targetMinWidth)
                SplitView.preferredWidth: root.rightPaneRevealWidth
                SplitView.maximumWidth: Math.max(root.rightPaneRevealWidth,
                                                 rightPaneContainer.targetMaxWidth)
                onWidthChanged: root.reportRenderedPane("right", rightPaneContainer)
                onVisibleChanged: root.reportRenderedPane("right", rightPaneContainer)
                color: "transparent"
                clip: true

                RowLayout {
                    anchors.fill: parent
                    spacing: 0

                    // Issue #825：工具 pane（ToolPane 角色）—— 只显示 rail 选中的那个工具内容。
                    RightDrawer {
                        id: rightDrawerRect
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        dt: root.dt
                        editorBackendRef: root.editorBackendRef
                        editorControllerRef: editorController
                        isOpen: root.drawerOpen
                        keepVisible: rightPaneContainer.contentRetained
                        selectedTool: root.drawerTool
                        // Issue #835：透传星图后端与 appState 给 RightDrawer（任务 4 已加属性）。
                        starmapBackendRef: root.starmapBackendRef
                        // 每作品保存内嵌星图的上次查看位置。
                        workspaceBackendRef: root.workspaceBackendRef
                        // Issue #1074：补齐内嵌星图的三个 required 依赖。
                        globalLibraryModelRef: root.globalLibraryModelRef
                        projectLibraryModelRef: root.projectLibraryModelRef
                        treeBackendRef: root.treeBackendRef
                        annotationBackendRef: root.annotationBackendRef
                        searchBackendRef: root.searchBackendRef
                        referenceNeighbors: root.referenceNeighborRefs
                        aiAvailable: root.aiAvailable
                        aiEnabled: root.aiEnabled
                        agentCliBackendRef: root.agentCliBackendRef
                        agentRuntimeBackendRef: root.agentRuntimeBackendRef
                        workspaceProjectTitle: root.workspaceProjectTitle
                        // Issue #835 评论 6019713847: 透传真实 StarMapController 给 RightDrawer，
                        // StarMapPage 据此调 listStarmaps() 读真实根星图。
                        starMapControllerRef: root.starMapControllerRef
                        appState: root.appState
                        onAnnotationTargetActivated: function(target) {
                            root.flushActiveEditorBeforeSync(function(ok) {
                                if (ok)
                                    root.annotationTargetRequested(target)
                                else if (root.editorBackendRef)
                                    root.editorBackendRef.save_status = root.preSyncFlushFailureReason
                            })
                        }
                        onToolRequested: function(toolKey) {
                            root.requestToolPaneOpen(toolKey, true)
                        }
                        onExitToStarmapPageRequested: function(starmapId, title) {
                            root.exitToStarmapPageRequested(starmapId, title)
                        }
                        // Issue #757 评论 5818193510 第 5 点：冲突侧栏绑定。
                        syncBackendRef: root.syncBackendRef
                        workspaceProjectId: root.workspaceProjectId
                        hasConflicts: root.hasConflicts
                        // Issue #770 评论 5842877986: 透传完整冲突快照给 RightDrawer，
                        // 不再让 RightDrawer/SyncConflictPanel 各自查一份。
                        syncConflicts: root.syncConflicts
                        // Issue #762 评论 5826175490 第 4 点：透传请求的冲突路径给 RightDrawer。
                        // requestedConflictPath 是单向输入，SyncConflictPanel 绝不在内部赋值。
                        requestedConflictPath: root.conflictPath
                        onCloseRequested: root.closeToolPane()
                        onConflictToolRequested: {
                            // 冲突刚产生或解决后刷新 — 选中 rail 的「冲突」工具。
                            // allowCollapseLeft=false：冲突自动弹出不该顺手收起用户的章节栏，
                            // 放不下就直接回滚（冲突入口仍在全局同步面板里）。
                            root.requestToolPaneOpen("conflict", false);
                            root.refreshConflictList();
                        }
                    }

                    WritingToolRail {
                        id: toolRailRect
                        visible: rightPaneContainer.railShown
                        Layout.preferredWidth: rightPaneContainer.railShown ? root.toolRailWidth : 0
                        Layout.minimumWidth: rightPaneContainer.railShown ? root.toolRailWidth : 0
                        Layout.maximumWidth: rightPaneContainer.railShown ? root.toolRailWidth : 0
                        Layout.fillHeight: true
                        dt: root.dt
                        hasConflicts: root.hasConflicts
                        hasCorrections: editorController.correctionSuggestions.length > 0
                        selectedTool: root.drawerOpen ? root.drawerTool : ""
                        railWidth: root.toolRailWidth
                        // 再点当前已展开的工具键收起工具内容；底部按钮只缩回工具轨。
                        onToolRequested: function(toolKey) {
                            var targetTool = toolKey || "starmap"
                            if (root.drawerOpen && root.drawerTool === targetTool) {
                                root.closeToolPane()
                                return
                            }
                            root.requestToolPaneOpen(targetTool, true)
                        }
                        onHideRequested: {
                            root.toolRailHidden = true;
                            root.requestEditorFocus();
                        }
                    }
                }
            }
            } // end SplitView paneSplitView
        } // end content RowLayout

    Connections {
        target: root.settingsBackendRef
        function onSettings_changed() {
            editorController.applyCurrentSettings();
        }
    }

    // Issue #721: 删除 onIsDarkChanged -> applyCurrentSettings() 连接。
    // 主题切换不需要进入 applyCurrentSettings()——正文/选区/光标颜色已通过
    // text_color/selection_color/selected_text_color/cursor_color 绑定自动下发，
    // Rust 侧各自走 color_only_changed() -> request_scene_rebuild()，不会清空动画。
    // 上面 settingsBackendRef.onSettings_changed 仍保留，它只保护保存，不控制编辑器动画。

    Connections {
        target: editorController
        function onChapterIdChanged() {
            if (editorController.chapterId) {
                root.requestEditorFocus();
                // 保存导航状态（包含当前章节信息）
                if (root.workspaceBackendRef) {
                    root.workspaceBackendRef.save_last_navigation_state(
                        "writing",
                        root.workspaceProjectId || "",
                        editorController.volumeId || "",
                        editorController.chapterId || "",
                        ""
                    );
                }
            }
        }
    }

    // Issue #757 评论 5818193510 第 5 点：刷新当前作品的冲突列表。
    // Issue #762 评论 5826175490 第 3 点：不再只由 sync_action_completed 触发——打开作品、
    // 切换作品、sync_conflicts_changed 时都调，已有冲突不需要用户先手动同步一次才看得到。
    // 不在 QML 维护第二份可编辑正文，只通过 SyncBackend QML 方法拿冲突列表。
    function refreshConflictList() {
        var sb = root.syncBackendRef;
        if (!sb || !root.workspaceProjectId) {
            root.syncConflicts = [];
            return;
        }
        var raw = sb.list_sync_conflicts("project", root.workspaceProjectId);
        var resp;
        try { resp = JSON.parse(raw); } catch (e) { resp = null; }
        if (resp && resp.success && resp.data && resp.data.conflicts) {
            // Issue #770 评论 5842877986: 把完整数组写进 syncConflicts（唯一快照），
            // 不再只设 hasConflicts 布尔。RightDrawer/SyncConflictPanel 都消费这一份。
            root.syncConflicts = resp.data.conflicts;
        } else {
            root.syncConflicts = [];
        }
        // Issue #757 评论 5819894306 第 3 点：最后一个冲突解决后自动退出冲突工具。
        // hasConflicts 为 false 且工具 pane 停在「冲突」时，收起 pane，
        // 避免落到没有内容的工具状态。仍由 WritingWorkspace 统一持有工具状态，
        // 不让 RightDrawer 自己猜外部 drawer 状态。
        if (!root.hasConflicts && root.drawerTool === "conflict") {
            root.drawerTool = "starmap";
        }
    }

    function checkConflictsAfterSync() {
        // Issue #762 评论 5826175490 第 2/3 点：不再依赖 sync_operation_state 的最终 status。
        // 冲突是持久状态，和"当前有没有正在跑一轮同步"是两回事——只要本地确实有
        // unresolved conflict 就刷新并选中冲突工具，status 说什么不影响判断。
        root.refreshConflictList();
        if (root.hasConflicts) {
            root.requestToolPaneOpen("conflict", false);
        }
    }

    // Issue #762 评论 5826175490 第 4 点：外部（SyncPage 全局冲突入口）请求选中某条冲突。
    // 用显式方法而不是只靠 conflictPath 属性变化，保证已打开同一作品、重复请求同一路径时
    // 也会重新刷新并切到冲突工具。打开目标作品由 main.qml 负责，不要求同步先结束。
    function openConflictPath(path) {
        root.conflictPath = path || "";
        root.refreshConflictList();
        if (root.conflictPath && root.hasConflicts) {
            root.requestToolPaneOpen("conflict", false);
        }
    }

    Connections {
        target: root.syncBackendRef
        function onSync_action_completed() {
            root.checkConflictsAfterSync();
            // Issue #1064：同步回流只恢复 Core 缓存中的校对结果，不立即扫描；
            // 待检查区间交给前台 60s 周期或手动校对。
            if (editorController.chapterId) {
                editorController.requestCorrectionSnapshot();
            }
        }
    }

    // Issue #762 评论 5826175490 第 3 点：监听 sync_conflicts_changed 信号。
    // SyncBackend 在同步开始前 / 每个 target 结束 / 整轮同步结束 / resolve 成功后都会发，
    // 同步过程中新产生的冲突立即出现在冲突 tab，不必等 30 秒的全量同步跑完。
    Connections {
        target: root.syncBackendRef
        function onSync_conflicts_changed() {
            root.refreshConflictList();
        }
    }


    // 宽屏折叠把手：贴边窄悬浮把手，收起后只剩把手本身，
    // 空 pane 由 SplitView 忽略不可见子项自然让出宽度，不留空占位。
    // 把手只改 Qt UI 布局，不进入 Core 编辑事务——编辑会话不受影响。
    Rectangle {
        id: leftPaneHandle
        z: 50
        width: Kirigami.Units.gridUnit
        height: Kirigami.Units.gridUnit * 3.5
        radius: width / 2
        color: leftPaneHandleHover.containsMouse || leftPaneHandleHover.pressed
                   ? Kirigami.Theme.alternateBackgroundColor
                   : Kirigami.Theme.backgroundColor
        border.color: leftPaneHandleHover.containsMouse
            ? Kirigami.Theme.focusColor
            : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
        border.width: 1
        x: root.chapterNavigationShown || root.sidebarRevealWidth > 0.5
           ? Math.max(Kirigami.Units.smallSpacing,
                      Math.min(root.width - width - Kirigami.Units.smallSpacing,
                               sidebarRect.width - width / 2))
           : Kirigami.Units.smallSpacing
        y: Math.round((root.height - height) / 2)

        Behavior on color { ColorAnimation { duration: motion.hoverMs } }
        Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }

        Kirigami.Icon {
            anchors.centerIn: parent
            source: root.chapterNavigationShown ? "arrow-left" : "arrow-right"
            color: Kirigami.Theme.textColor
            implicitWidth: Kirigami.Units.iconSizes.smallMedium
            implicitHeight: Kirigami.Units.iconSizes.smallMedium
        }

        MouseArea {
            id: leftPaneHandleHover
            anchors.fill: parent
            anchors.margins: -Kirigami.Units.smallSpacing
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                if (root.chapterNavigationShown) {
                    root.closeChapterNavigation();
                    root.requestEditorFocus();
                } else {
                    root.requestChapterNavigationOpen();
                }
            }
        }
    }

    ToolButton {
        objectName: "writingToolRailRestore"
        visible: root.toolRailHidden
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        // 与工具轨内竖直居中的缩回钮使用同一坐标与尺寸。
        anchors.rightMargin: Math.round(Kirigami.Units.smallSpacing / 2)
        z: 50
        width: Math.round(root.toolRailWidth - Kirigami.Units.smallSpacing)
        height: Math.max(Kirigami.Units.gridUnit * 2.4, implicitHeight)
        text: qsTr("显示右侧工具栏")
        display: AbstractButton.IconOnly
        icon.name: "go-previous"
        icon.source: "qrc:/icons/starmap-chevron-left.svg"
        icon.color: Kirigami.Theme.textColor
        icon.width: Kirigami.Units.iconSizes.smallMedium
        icon.height: Kirigami.Units.iconSizes.smallMedium
        ToolTip.visible: hovered
        ToolTip.text: text
        onClicked: root.toolRailHidden = false
    }

    // 正文页不再在正文上覆盖“引用关系”浮层：这里只保留邻居查询供正文/章节树描边
    // 与右栏星图卡片、内嵌画布使用；引用目标的展示和打开都走右栏。
    ReferenceOverlay {
        id: referenceNeighborsQuery
        visible: false
        drawingAllowed: false
        annotationBackendRef: root.annotationBackendRef
        query: root.referenceQuery
    }

}
