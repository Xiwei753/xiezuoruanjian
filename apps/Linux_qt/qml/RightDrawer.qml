// =============================================================================
// RightDrawer.qml — 工作台工具 pane（Core 的 ToolPane 角色 / Issue #900 KDE）
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：显示最右 WritingToolRail 选中的那一个工具的真实内容
// 约束：
//   - Issue #825：工具的选择/展开收起归最右竖向 rail，本组件只渲染内容；
//     顶部横向 tab 条已删除（工具入口只有 rail 一处，避免第二套导航）。
//   - 顶部工具条带 ToolbarTrailing 的同步 / 搜索 / 设置不搬到这里。
//   - 内容全部复用现有真实组件，不新造第二份工具状态。
//
// Issue #900：外观迁移到 Breeze + Kirigami 主题色，关闭按钮换成 Breeze
//   window-close 图标；elevation / appShadow 属性签名保留（不再自绘阴影）。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt

    // 旧的自绘阴影入参，Issue #900 后不再使用，仅保留属性签名。
    property int elevation: 3
    property var appShadow: null

    property var editorBackendRef: null
    // 校对面板只消费 WritingWorkspace 中同一个 EditorController。
    property var editorControllerRef: null
    property var annotationBackendRef: null
    property var searchBackendRef: null
    property bool aiAvailable: false
    property bool aiEnabled: false
    // Issue #1014：AI 面板与设置页共享同一个 Agent CLI 后端。
    property var agentCliBackendRef: null
    // Issue #1016：写作与星图共用同一个 Agent 会话运行时。
    property var agentRuntimeBackendRef: null
    property string workspaceProjectTitle: ""
    property string aiContextLabel: ""
    property var pendingLinkSource: null
    property string pendingLinkId: ""
    property var pendingLinkTarget: null
    // Issue #835：星图预览所需后端与全局状态，由 WritingWorkspace 透传，
    // 再下发给 StarMapPreviewPage，不在 RightDrawer 内部自造星图数据。
    property var starmapBackendRef: null
    // 每作品星图查看位置的持久化后端（WritingWorkspace 的 WorkspaceBackend）。
    property var workspaceBackendRef: null
    // Issue #1074：内嵌 StarMapWorkspace 的 required 依赖，由 WritingWorkspace 透传。
    // required 属性在对象创建时即校验，缺一就会让整个写作区实例化失败。
    required property var globalLibraryModelRef
    required property var projectLibraryModelRef
    required property var treeBackendRef
    // Issue #835 评论 6019713847: StarMapPage 通过 StarMapController 读真实根星图，
    // 不用写死卡片的 StarMapPreviewPage 占位。starMapControllerRef 由
    // WritingWorkspace 透传（main.qml 注入 globalStarMapController）。
    property var starMapControllerRef: null
    property var appState: ({})
    property bool isOpen: false
    // 外部容器收起动画期间保留内容可见，直到栏宽滑到工具轨宽度。
    property bool keepVisible: false
    // Issue #829：当前工具 key（"" 表示 pane 收起）。
    // 手稿固定入口是 starmap / ai / correction；conflict 只在确有冲突时追加。
    // stats 旧内容仍保留给已有调用，不再作为宽屏 rail 的常驻入口。
    // 由 WritingWorkspace 单向注入，本组件不自己改。
    property string selectedTool: ""
    // Issue #757 评论 5818193510 第 5 点：冲突侧栏支持。
    // syncBackendRef + workspaceProjectId 透传给 SyncConflictPanel。
    // hasConflicts 控制 rail 上「冲突」入口显隐。
    property var syncBackendRef: null
    property string workspaceProjectId: ""
    property bool hasConflicts: false
    // Issue #770 评论 5842877986: 完整冲突快照，由 WritingWorkspace 透传，
    // 再下发给 SyncConflictPanel，不在 RightDrawer 内部调 list_sync_conflicts。
    property var syncConflicts: []
    // Issue #762 评论 5826175490 第 4 点：外部请求的冲突路径，透传给 SyncConflictPanel。
    // requestedConflictPath 是单向输入，SyncConflictPanel 绝不在内部赋值。
    property string requestedConflictPath: ""

    // Issue #835 评论 6020221770: 右工具面板仍属于写作工作台，不切 route。
    // 点根星图后内嵌真实 StarMapWorkspace，返回时退回右栏里的 StarMapPage 列表。
    // embeddedStarmapId 非空 = 正在看某个根星图的 Canvas；空 = 看根星图列表。
    property string embeddedStarmapId: ""
    property string embeddedStarmapTitle: ""
    // 写作区当前引用关系的对端对象；只在右栏星图列表做静态高亮，
    // 不改变星图自身的选择/打开语义。
    property var referenceNeighbors: []
    // 从右栏星图列表点开被引用的星图时，等内嵌画布就绪后定位并高亮目标。
    property var pendingEmbeddedReferenceTarget: null
    // 每作品记住上次内嵌星图的根图、子图路径和镜头；待恢复/待保存状态都只
    // 存在端侧，不进入星图业务数据或同步。
    property var pendingEmbeddedViewRestore: null
    property bool embeddedViewSaveDirty: false
    property string _embeddedStarmapProjectId: ""

    // ── 工具面板惰性实例化 ──
    // 进入写作区时右栏默认收起，不能把所有工具面板（AI 会话、星图列表、内嵌
    // 星图画布、校对、标签、统计、冲突）一次性建出来——隐藏面板的属性绑定
    // （例如标签面板的 textRevision → 多次 FFI 刷新）仍会随正文编辑求值。
    // 每个面板首次被选中时才创建，之后保留实例，切走再切回不丢未提交状态。
    property bool aiPanelLoaded: false
    property bool tagsPanelLoaded: false
    property bool correctionPanelLoaded: false
    property bool statsPanelLoaded: false
    property bool conflictPanelLoaded: false
    property bool starmapListLoaded: false
    // 内嵌星图工作区只在用户真正打开某个根星图时创建；退出回列表（
    // embeddedStarmapId 置空）后随之销毁。外部访问统一经这个只读别名，
    // Loader 还没实例化时返回 null。
    readonly property var embeddedStarmap: embeddedStarmapLoader.item

    function embeddedViewSnapshot() {
        if (String(root.embeddedStarmapId || "") === "")
            return null
        var projectId = String(root._embeddedStarmapProjectId
                || root.workspaceProjectId || "")
        if (projectId === "")
            return null
        var workspaceView = root.embeddedStarmap
        if (!workspaceView
                || String(workspaceView.starmapId || "")
                    !== String(root.embeddedStarmapId))
            return null
        if (!workspaceView.currentStarmapViewState)
            return null
        var view = workspaceView.currentStarmapViewState()
        if (!view || String(view.starmapId || "") !== String(root.embeddedStarmapId))
            return null
        return {
            projectId: projectId,
            starmapId: String(root.embeddedStarmapId),
            title: String(root.embeddedStarmapTitle || ""),
            routeSegmentsJson: String(view.routeSegmentsJson || "[]"),
            zoom: Number(view.zoom),
            panX: Number(view.panX),
            panY: Number(view.panY),
            viewWidth: Number(view.viewWidth),
            viewHeight: Number(view.viewHeight)
        }
    }

    function saveEmbeddedViewState(view) {
        if (!view || !root.workspaceBackendRef
                || !root.workspaceBackendRef.save_project_starmap_view)
            return false
        try {
            var raw = JSON.parse(String(
                root.workspaceBackendRef.save_project_starmap_view(
                    String(view.projectId || ""),
                    String(view.starmapId || ""),
                    String(view.title || ""),
                    String(view.routeSegmentsJson || "[]"),
                    Number(view.zoom), Number(view.panX), Number(view.panY),
                    Number(view.viewWidth), Number(view.viewHeight)) || "{}"))
            return !!(raw && raw.success === true)
        } catch (e) {
            return false
        }
    }

    function scheduleEmbeddedViewSave() {
        if (root.pendingEmbeddedViewRestore || root.embeddedStarmapId === ""
                || !root.workspaceBackendRef)
            return false
        if (String(root._embeddedStarmapProjectId || "") === "")
            root._embeddedStarmapProjectId = String(root.workspaceProjectId || "")
        root.embeddedViewSaveDirty = true
        embeddedViewSaveTimer.restart()
        return true
    }

    function commitPendingEmbeddedViewSave() {
        embeddedViewSaveTimer.stop()
        if (!root.embeddedViewSaveDirty)
            return false
        root.embeddedViewSaveDirty = false
        return root.saveEmbeddedViewState(root.embeddedViewSnapshot())
    }

    function clearStoredEmbeddedView(projectId) {
        var project = String(projectId || "")
        if (!project || !root.workspaceBackendRef
                || !root.workspaceBackendRef.clear_project_starmap_view)
            return false
        try {
            var raw = JSON.parse(String(
                root.workspaceBackendRef.clear_project_starmap_view(project) || "{}"))
            return !!(raw && raw.success === true)
        } catch (e) {
            return false
        }
    }

    function restoreEmbeddedStarmapView() {
        if (!root.isOpen || root.selectedTool !== "starmap"
                || root.embeddedStarmapId !== "" || root.pendingEmbeddedViewRestore
                || !root.workspaceBackendRef
                || !root.workspaceBackendRef.get_project_starmap_view
                || String(root.workspaceProjectId || "") === "")
            return false
        var raw = null
        try {
            raw = JSON.parse(String(
                root.workspaceBackendRef.get_project_starmap_view(
                    String(root.workspaceProjectId)) || "{}"))
        } catch (e) {
            return false
        }
        if (!raw || raw.found !== true || String(raw.starmapId || "") === "")
            return false
        root._embeddedStarmapProjectId = String(root.workspaceProjectId)
        root.pendingEmbeddedViewRestore = {
            projectId: String(root.workspaceProjectId),
            starmapId: String(raw.starmapId),
            title: String(raw.title || ""),
            routeSegmentsJson: String(raw.routeSegmentsJson || "[]"),
            zoom: Number(raw.zoom),
            panX: Number(raw.panX),
            panY: Number(raw.panY),
            viewWidth: Number(raw.viewWidth),
            viewHeight: Number(raw.viewHeight)
        }
        root.embeddedStarmapTitle = String(raw.title || "")
        root.embeddedStarmapId = String(raw.starmapId)
        Qt.callLater(root.applyPendingEmbeddedViewRestore)
        return true
    }

    function applyPendingEmbeddedViewRestore() {
        var pending = root.pendingEmbeddedViewRestore
        if (!pending)
            return false
        if (!root.isOpen || root.selectedTool !== "starmap")
            return false
        if (String(pending.projectId || "") !== String(root.workspaceProjectId || "")) {
            root.pendingEmbeddedViewRestore = null
            return false
        }
        if (String(pending.starmapId || "") !== String(root.embeddedStarmapId || "")) {
            root.pendingEmbeddedViewRestore = null
            return false
        }
        var workspaceView = root.embeddedStarmap
        if (!workspaceView
                || String(workspaceView.starmapId || "")
                    !== String(pending.starmapId)
                || !workspaceView.restoreStarmapView)
            return false
        if (!workspaceView.restoreStarmapView(pending)) {
            // 记录已失效：清除该作品的旧位置并回到星图列表。
            root.clearStoredEmbeddedView(pending.projectId)
            root.pendingEmbeddedViewRestore = null
            root._embeddedStarmapProjectId = ""
            root.embeddedStarmapId = ""
            root.embeddedStarmapTitle = ""
            root.embeddedViewSaveDirty = false
            return false
        }
        root.pendingEmbeddedViewRestore = null
        root.embeddedViewSaveDirty = false
        root.scheduleEmbeddedViewSave()
        return true
    }

    function applyPendingEmbeddedReferenceTarget() {
        var pending = root.pendingEmbeddedReferenceTarget
        if (!pending || root.embeddedStarmapId === "")
            return false
        var workspaceView = root.embeddedStarmap
        if (!workspaceView || !workspaceView.visible
                || String(workspaceView.starmapId || "")
                    !== String(root.embeddedStarmapId))
            return false
        if (!workspaceView.revealLibraryReference)
            return false
        if (!workspaceView.revealLibraryReference(
                    String(pending.starmapId || ""), pending.target || {}))
            return false
        root.pendingEmbeddedReferenceTarget = null
        return true
    }

    // 内嵌星图的返回入口：子星图沿 Core 路由返回父星图；根画布经
    // StarMapWorkspace.navigateBack 发出 backClicked，由 onBackClicked 回到
    // 右栏的星图页面（根星图列表），route 始终留在写作区。
    function leaveEmbeddedStarmap() {
        var workspaceView = root.embeddedStarmap
        if (!workspaceView || !workspaceView.visible)
            return false
        return workspaceView.navigateBack()
    }

    // 内嵌星图当前活动画布离开前先提交内嵌星图节点编辑；失败保留草稿。
    function flushEmbeddedStarmapEdit() {
        var workspaceView = root.embeddedStarmap
        if (!workspaceView || !workspaceView.visible)
            return true
        if (!workspaceView.flushPendingNodeEdit)
            return true
        return workspaceView.flushPendingNodeEdit() === true
    }

    // 用户显式退出写作区，进入完整星图页面（route=starmap）：先提交节点
    // 编辑；正文保存屏障由壳层在收到信号后异步完成。
    function requestExitToStarmapPage() {
        if (root.embeddedStarmapId === "")
            return false
        if (!root.flushEmbeddedStarmapEdit())
            return false
        root.scheduleEmbeddedViewSave()
        root.commitPendingEmbeddedViewSave()
        root.exitToStarmapPageRequested(root.embeddedStarmapId, root.embeddedStarmapTitle)
        return true
    }

    signal closeRequested()
    signal toolRequested(string toolKey)
    // 冲突入口被请求时发出（hasConflicts 从 false 变 true），外部据此选中冲突工具。
    signal conflictToolRequested()
    signal annotationTargetActivated(var target)
    // 内嵌星图退出到完整星图页面的显式请求，由写作区转给壳层。
    signal exitToStarmapPageRequested(string starmapId, string title)

    // Issue #825：工具 key → 标题 + 是否可用。
    // 可用性与入口都由 rail 表达，这里只用于标题文字，不再自行决定显隐。
    function toolTitle(toolKey) {
        if (toolKey === "starmap") return qsTr("星图")
        if (toolKey === "tags") return qsTr("标签")
        if (toolKey === "ai") return qsTr("AI")
        if (toolKey === "correction") return qsTr("校对")
        if (toolKey === "conflict") return qsTr("冲突")
        return qsTr("统计")
    }

    color: "transparent"
    clip: true
    // Issue #1014：本组件只负责工具内容；折叠/展开由 WritingWorkspace 的
    // 右侧容器统一控制，容器收起时 rail 与本面板一起消失。
    visible: isOpen || keepVisible

    MotionTokens { id: motion }

    // 工具切换 / 首次展开时，内容淡入并轻微上移，开关仍由外部 isOpen 决定。
    NumberAnimation {
        id: panelContentFade
        target: contentArea
        property: "opacity"
        from: 0
        to: 1
        duration: motion.menuMs
        easing.type: Easing.OutCubic
    }
    NumberAnimation {
        id: panelContentSlide
        target: contentTranslate
        property: "y"
        from: Kirigami.Units.smallSpacing
        to: 0
        duration: motion.menuMs
        easing.type: Easing.OutCubic
    }
    function animatePanelContentIn() {
        panelContentFade.restart()
        panelContentSlide.restart()
    }

    Timer {
        id: embeddedViewSaveTimer
        interval: 300
        repeat: false
        onTriggered: root.commitPendingEmbeddedViewSave()
    }

    // 按作品恢复内嵌星图位置；切走作品/工具或收起面板前先把最新位置落盘。
    // 首次选中才把对应面板标记为已加载（惰性实例化的开关）。面板初始值
    // 可能直接就是某个工具（右栏上次保持展开），所以初始化/展开时也要调用。
    function markCurrentPanelLoaded() {
        if (root.selectedTool === "starmap") root.starmapListLoaded = true
        else if (root.selectedTool === "ai") root.aiPanelLoaded = true
        else if (root.selectedTool === "correction") root.correctionPanelLoaded = true
        else if (root.selectedTool === "tags") root.tagsPanelLoaded = true
        else if (root.selectedTool === "stats") root.statsPanelLoaded = true
        else if (root.selectedTool === "conflict") root.conflictPanelLoaded = true
    }

    onIsOpenChanged: {
        if (root.isOpen) {
            root.markCurrentPanelLoaded()
            root.animatePanelContentIn()
            Qt.callLater(root.restoreEmbeddedStarmapView)
            if (root.selectedTool === "starmap" && root.embeddedStarmapId !== "")
                Qt.callLater(root.applyPendingEmbeddedViewRestore)
        } else {
            root.commitPendingEmbeddedViewSave()
        }
    }
    onSelectedToolChanged: {
        root.markCurrentPanelLoaded()
        root.animatePanelContentIn()

        if (root.selectedTool === "starmap") {
            Qt.callLater(root.restoreEmbeddedStarmapView)
            if (root.embeddedStarmapId !== "")
                Qt.callLater(root.applyPendingEmbeddedViewRestore)
        } else {
            root.commitPendingEmbeddedViewSave()
        }
    }
    onWorkspaceProjectIdChanged: {
        root.commitPendingEmbeddedViewSave()
        root.pendingEmbeddedViewRestore = null
        root.embeddedViewSaveDirty = false
        root.pendingEmbeddedReferenceTarget = null
        if (root.embeddedStarmapId !== "") {
            root.embeddedStarmapId = ""
            root.embeddedStarmapTitle = ""
        }
        root._embeddedStarmapProjectId = ""
        Qt.callLater(root.restoreEmbeddedStarmapView)
    }
    onWorkspaceBackendRefChanged: Qt.callLater(root.restoreEmbeddedStarmapView)
    Component.onCompleted: {
        root.markCurrentPanelLoaded()
        Qt.callLater(root.restoreEmbeddedStarmapView)
    }
    Component.onDestruction: {
        try {
            root.commitPendingEmbeddedViewSave()
        } catch (e) {
            // 卸载阶段星图表单可能已销毁；节流计时器已覆盖绝大多数情况。
        }
    }

    Rectangle {
        id: drawerPanel
        anchors.fill: parent
        color: Kirigami.Theme.alternateBackgroundColor

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            // Issue #825：pane 头部只留「当前工具标题 + 关闭」；内嵌星图时额外
            // 提供返回星图列表/父星图与退出到完整星图页面的入口。原来的横向
            // tab 条已删除，工具切换入口统一在最右 WritingToolRail。
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 2.4

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Kirigami.Units.smallSpacing
                    anchors.rightMargin: Kirigami.Units.smallSpacing
                    spacing: Kirigami.Units.smallSpacing

                    // Issue #1014：折叠控制上移到右侧容器层级（rail 底部按钮 +
                    // 窗口右缘恢复按钮），工具面板头部不再单独持有折叠箭头。
                    // 内嵌星图时保留返回入口：根画布退回星图列表，子画布返回父星图。
                    ToolButton {
                        id: embeddedStarmapBackButton
                        visible: root.selectedTool === "starmap"
                            && root.embeddedStarmapId !== ""
                        icon.name: "go-previous"
                        icon.width: Kirigami.Units.iconSizes.small
                        icon.height: Kirigami.Units.iconSizes.small
                        display: AbstractButton.IconOnly
                        flat: true
                        Layout.alignment: Qt.AlignVCenter
                        text: root.embeddedStarmap
                            ? (root.embeddedStarmap.focusIsRoot
                               ? qsTr("返回星图列表") : qsTr("返回父星图"))
                            : qsTr("返回星图列表")
                        ToolTip.visible: hovered
                        ToolTip.text: embeddedStarmapBackButton.text
                        onClicked: root.leaveEmbeddedStarmap()
                    }

                    Label {
                        text: root.toolTitle(root.selectedTool)
                        color: Kirigami.Theme.textColor
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }

                    // 内嵌星图时显式离开写作区，进入完整星图页面（route=starmap）。
                    ToolButton {
                        id: exitStarmapPageButton
                        visible: root.selectedTool === "starmap"
                            && root.embeddedStarmapId !== ""
                        icon.name: "view-fullscreen"
                        icon.width: Kirigami.Units.iconSizes.small
                        icon.height: Kirigami.Units.iconSizes.small
                        display: AbstractButton.IconOnly
                        flat: true
                        Layout.alignment: Qt.AlignVCenter
                        text: qsTr("退出到星图页面")
                        ToolTip.visible: hovered
                        ToolTip.text: exitStarmapPageButton.text
                        onClicked: root.requestExitToStarmapPage()
                    }

                    // Close button
                    ToolButton {
                        icon.name: "window-close"
                        icon.width: Kirigami.Units.iconSizes.small
                        icon.height: Kirigami.Units.iconSizes.small
                        display: AbstractButton.IconOnly
                        flat: true
                        Layout.alignment: Qt.AlignVCenter
                        onClicked: root.closeRequested()
                    }
                }
            }

            // Divider
            Kirigami.Separator {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
            }

            // Content area
            Item {
                id: contentArea
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                transform: Translate { id: contentTranslate }

                // Issue #1016：AI 面板承载真实会话；Agent CLI 清单收为
                // 可展开的管理区，与设置页共享同一份选择。
                Loader {
                    id: aiPanelLoader
                    anchors.fill: parent
                    active: root.aiPanelLoaded
                    sourceComponent: Component {
                        AiToolPanel {
                            visible: root.selectedTool === "ai"
                            anchors.fill: parent
                            dt: root.dt
                            agentCliBackendRef: root.agentCliBackendRef
                            runtimeBackendRef: root.agentRuntimeBackendRef
                            // Issue #1028：内嵌星图工作区打开时，AI 面板使用该画布的
                            // 真实作品/根图/活动图身份；退出内嵌星图后恢复写作作品范围。
                            // 内嵌星图工作区本身也由 Loader 惰性创建，未实例化时先给
                            // 空身份，等 root.embeddedStarmap 出现后绑定自动刷新。
                            workspaceProjectId: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.annotationProjectId
                                : root.workspaceProjectId
                            workspaceProjectTitle: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.starmapTitle
                                : root.workspaceProjectTitle
                            starmapRootId: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.aiStarmapRootId : ""
                            starmapActiveId: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.aiStarmapActiveId : ""
                            starmapPathJson: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.aiStarmapPathJson : "[]"
                            starmapRouteKey: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.aiStarmapRouteKey : ""
                            // Issue #1028：写作页与内嵌星图页共用 Runtime；只有真正
                            // 显示在工具抽屉里的 AI 面板才能更新 scope。
                            scopeActive: root.visible && root.selectedTool === "ai"
                            scopeOwner: root.embeddedStarmapId !== ""
                                ? "starmap-embedded-ai" : "writing-ai"
                            contextLabel: root.aiContextLabel
                        }
                    }
                }

                // Issue #835 评论 6020221770: 星图工具区分两态，都在右栏内渲染，
                // 不切 route、不销毁 WritingWorkspace。
                // 未选根星图：StarMapPage 列表，通过 StarMapController.listStarmaps()
                // 读真实根星图。点某个根星图后切到嵌入态。
                Loader {
                    id: embeddedStarmapListLoader
                    anchors.fill: parent
                    active: root.starmapListLoaded
                    sourceComponent: Component {
                        StarMapPage {
                            id: embeddedStarmapList
                            visible: root.selectedTool === "starmap" && root.embeddedStarmapId === ""
                            anchors.fill: parent
                            dt: root.dt
                            starmapBackendRef: root.starmapBackendRef
                            annotationBackendRef: root.annotationBackendRef
                            starMapController: root.starMapControllerRef
                            appState: root.appState
                            referenceNeighbors: root.referenceNeighbors

                            onOpenStarmap: function(starmapId, title) {
                                root.pendingEmbeddedViewRestore = null
                                root.embeddedViewSaveDirty = false
                                root._embeddedStarmapProjectId = String(root.workspaceProjectId)
                                root.embeddedStarmapId = starmapId
                                root.embeddedStarmapTitle = title
                                root.pendingEmbeddedReferenceTarget =
                                    embeddedStarmapList.referenceTargetForStarmap(starmapId)
                                Qt.callLater(root.applyPendingEmbeddedReferenceTarget)
                            }
                            onReferenceTargetRequested: function(target) {
                                root.annotationTargetActivated(target)
                            }
                        }
                    }
                }

                // 选中根星图后：内嵌真实 StarMapWorkspace（含 StarMapCanvas），
                // starmapBackendRef 给 Workspace/Canvas，子星图沿现有焦点链工作。
                // 头部返回入口统一走 navigateBack()；根画布退出时清空
                // embeddedStarmapId 回到右栏的星图页面（列表），route 始终是 writing。
                Loader {
                    id: embeddedStarmapLoader
                    anchors.fill: parent
                    // 只有真正打开了某个内嵌星图根图才创建画布；退出回列表时销毁。
                    active: root.embeddedStarmapId !== ""
                    sourceComponent: Component {
                        StarMapWorkspace {
                            id: embeddedStarmapWorkspace
                            visible: root.selectedTool === "starmap" && root.embeddedStarmapId !== ""
                            anchors.fill: parent
                            dt: root.dt
                            starmapBackendRef: root.starmapBackendRef
                            // Issue #1074：补齐 StarMapWorkspace 的三个 required 依赖。
                            globalLibraryModelRef: root.globalLibraryModelRef
                            projectLibraryModelRef: root.projectLibraryModelRef
                            treeBackendRef: root.treeBackendRef
                            starmapId: root.embeddedStarmapId
                            starmapTitle: root.embeddedStarmapTitle
                            appState: root.appState
                            annotationBackendRef: root.annotationBackendRef
                            searchBackendRef: root.searchBackendRef
                            aiAvailable: root.aiAvailable
                            aiEnabled: root.aiEnabled
                            embedded: true
                            externalReferenceNeighbors: root.referenceNeighbors
                            onSceneGeometryReady: function(starmapId, routeKey) {
                                root.applyPendingEmbeddedViewRestore()
                                root.applyPendingEmbeddedReferenceTarget()
                                root.scheduleEmbeddedViewSave()
                            }
                            onViewStateChanged: root.scheduleEmbeddedViewSave()
                            onVisibleChanged: {
                                if (visible) {
                                    Qt.callLater(root.applyPendingEmbeddedViewRestore)
                                    Qt.callLater(root.applyPendingEmbeddedReferenceTarget)
                                }
                            }
                            onAnnotationToolRequested: function(toolKey) { root.toolRequested(toolKey) }
                            onAnnotationTargetRequested: function(target) {
                                root.annotationTargetActivated(target)
                            }

                            onBackClicked: {
                                embeddedViewSaveTimer.stop()
                                root.embeddedViewSaveDirty = false
                                root.pendingEmbeddedViewRestore = null
                                root.clearStoredEmbeddedView(root._embeddedStarmapProjectId
                                        || root.workspaceProjectId)
                                root._embeddedStarmapProjectId = ""
                                root.pendingEmbeddedReferenceTarget = null
                                // 清空 embeddedStarmapId 会让本 Loader 失活并销毁当前
                                // StarMapWorkspace；推迟到本轮信号处理结束后再改状态。
                                Qt.callLater(function() {
                                    root.embeddedStarmapId = ""
                                    root.embeddedStarmapTitle = ""
                                })
                            }
                        }
                    }
                }

                Loader {
                    id: correctionPanelLoader
                    anchors.fill: parent
                    active: root.correctionPanelLoaded
                    sourceComponent: Component {
                        CorrectionPanel {
                            visible: root.selectedTool === "correction"
                            anchors.fill: parent
                            editorControllerRef: root.editorControllerRef
                        }
                    }
                }

                Loader {
                    id: tagsPanelLoader
                    anchors.fill: parent
                    active: root.tagsPanelLoaded
                    sourceComponent: Component {
                        TagsPanel {
                            id: writingTagsPanel
                            visible: root.selectedTool === "tags"
                            anchors.fill: parent
                            dt: root.dt
                            annotationBackendRef: root.annotationBackendRef
                            searchBackendRef: root.searchBackendRef
                            chapterId: root.editorControllerRef ? root.editorControllerRef.chapterId : ""
                            projectId: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.annotationProjectId
                                : (root.editorControllerRef ? root.editorControllerRef.projectId : root.workspaceProjectId)
                            targetRef: root.embeddedStarmapId !== "" && root.embeddedStarmap
                                ? root.embeddedStarmap.annotationTargetRef
                                : (projectId && chapterId
                                    ? { kind: "chapter", projectId: projectId, objectId: chapterId } : null)
                            targetLabel: root.embeddedStarmapId !== ""
                                ? (writingTagsPanel.targetRef
                                   && (writingTagsPanel.targetRef.kind === "nodeAsset"
                                       || writingTagsPanel.targetRef.kind === "starMapNode")
                                    ? qsTr("星图节点")
                                    : writingTagsPanel.targetRef
                                      && writingTagsPanel.targetRef.kind === "nodeInstance"
                                        ? qsTr("星图节点实例")
                                        : writingTagsPanel.targetRef
                                          && (writingTagsPanel.targetRef.kind === "starMapEmbed"
                                              || writingTagsPanel.targetRef.kind === "embedInstance")
                                            ? qsTr("子星图") : root.embeddedStarmapTitle)
                                : (root.editorControllerRef ? root.editorControllerRef.chapterTitle : "")
                            allowSelectionAnchor: root.embeddedStarmapId === ""
                            textRevision: root.editorControllerRef && root.editorControllerRef.targetEditorItem
                                ? Number(root.editorControllerRef.targetEditorItem.text_revision) : 0
                            chapterText: root.editorControllerRef && root.editorControllerRef.getEditorPlainText
                                ? root.editorControllerRef.getEditorPlainText() : ""
                            baselineId: root.editorControllerRef && root.editorControllerRef.annotationNavigationSnapshot
                                ? String(root.editorControllerRef.annotationNavigationSnapshot.baselineId || "") : ""
                            selectionStartByte: root.editorControllerRef && root.editorControllerRef.targetEditorItem
                                ? Number(root.editorControllerRef.targetEditorItem.selection_start_byte) : -1
                            selectionEndByte: root.editorControllerRef && root.editorControllerRef.targetEditorItem
                                ? Number(root.editorControllerRef.targetEditorItem.selection_end_byte) : -1
                            onTargetActivated: function(target) { root.annotationTargetActivated(target) }
                            onLinkPickerRequested: function(sourceRef, link) {
                                root.pendingLinkSource = sourceRef
                                root.pendingLinkId = link ? String(link.linkId || "") : ""
                                root.pendingLinkTarget = link ? link.target : null
                                annotationLinkPickerPopup.open()
                            }
                            onChanged: {
                                if (root.editorControllerRef && root.editorControllerRef.refreshChapterAnnotations)
                                    root.editorControllerRef.refreshChapterAnnotations()
                            }
                        }
                    }
                }

                // 统计 — 复用现有 StatsPreviewPage
                Loader {
                    id: statsPanelLoader
                    anchors.fill: parent
                    active: root.statsPanelLoaded
                    sourceComponent: Component {
                        StatsPreviewPage {
                            dt: root.dt
                            editorBackendRef: root.editorBackendRef
                            starmapBackendRef: root.starmapBackendRef
                            appState: root.appState
                            visible: root.selectedTool === "stats"
                            anchors.fill: parent
                        }
                    }
                }

                // Issue #757 评论 5818193510 第 5 点：冲突 — 复用现有 SyncConflictPanel。
                // SyncConflictPanel 负责调 SyncBackend 拿冲突列表/预览/解决动作，
                // 不在 QML 维护第二份可编辑正文，不自己拼磁盘路径读 conflicts.json。
                Loader {
                    id: conflictPanelLoader
                    anchors.fill: parent
                    active: root.conflictPanelLoaded
                    sourceComponent: Component {
                        SyncConflictPanel {
                            visible: root.selectedTool === "conflict" && root.hasConflicts
                            anchors.fill: parent
                            dt: root.dt
                            syncBackendRef: root.syncBackendRef
                            projectId: root.workspaceProjectId
                            // Issue #770 评论 5842877986: 透传完整冲突快照和请求路径，
                            // 不再让 SyncConflictPanel 自己查一份。
                            conflicts: root.syncConflicts
                            requestedConflictPath: root.requestedConflictPath
                            onCloseRequested: root.closeRequested()
                            onConflictsResolved: {
                                // 解决一个冲突后刷新列表；若全部解决，外部应把 hasConflicts 置 false。
                                root.conflictToolRequested()
                            }
                        }
                    }
                }
            }
        }
    }

    MotionPopup {
        id: annotationLinkPickerPopup
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(620, Overlay.overlay ? Overlay.overlay.width - 48 : 620)
        height: Math.min(560, Overlay.overlay ? Overlay.overlay.height - 48 : 560)
        padding: 0
        contentItem: AnnotationLinkPicker {
            dt: root.dt
            searchBackendRef: root.searchBackendRef
            projectId: root.pendingLinkSource ? String(root.pendingLinkSource.projectId || "")
                : (root.editorControllerRef ? root.editorControllerRef.projectId : root.workspaceProjectId)
            sourceRef: root.pendingLinkSource
            initialTargets: root.pendingLinkTarget ? [root.pendingLinkTarget] : []
            onCancelled: annotationLinkPickerPopup.close()
            onTargetsSelected: function(targets) {
                if (!root.annotationBackendRef || !root.pendingLinkSource) return
                for (var i = 0; i < targets.length; ++i) {
                    if (i === 0 && root.pendingLinkId) {
                        root.annotationBackendRef.update_link_json(
                            String(root.pendingLinkSource.projectId), root.pendingLinkId,
                            JSON.stringify(root.pendingLinkSource), JSON.stringify(targets[i]))
                    } else {
                        root.annotationBackendRef.create_link_json(
                            JSON.stringify(root.pendingLinkSource), JSON.stringify(targets[i]))
                    }
                }
                root.pendingLinkId = ""
                root.pendingLinkTarget = null
                annotationLinkPickerPopup.close()
                Qt.callLater(function() {
                    if (tagsPanelLoader.item)
                        tagsPanelLoader.item.refresh()
                })
                if (root.editorControllerRef && root.editorControllerRef.refreshChapterAnnotations)
                    root.editorControllerRef.refreshChapterAnnotations()
            }
        }
    }

    // Issue #757 评论 5818193510 第 5 点：冲突刚产生时请求外部选中冲突工具。
    // 打开/切换由外部（WritingWorkspace）统一完成，RightDrawer 不自己控制 isOpen
    // 也不自己改 selectedTool（单向属性，由外部绑定）。
    onHasConflictsChanged: {
        if (root.hasConflicts) {
            root.conflictToolRequested()
        }
    }
}
