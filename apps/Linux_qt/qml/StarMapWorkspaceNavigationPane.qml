// =============================================================================
// StarMapWorkspaceNavigationPane.qml — 星图工作区左栏：星图目录与分隔条
// =============================================================================
//
// 从 StarMapWorkspace.qml 抽出的左栏视觉与目录回调接线；导航树状态仍由
// StarMapNavigationTree 持有，本组件通过 host 访问工作区状态并转交目录操作。
// =============================================================================

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: paneRoot
    property var host: null
    property var canvas: null
    MotionTokens { id: motion }

    readonly property bool paneVisible: leftPaneContainer.visible
    readonly property real paneX: leftPaneContainer.x
    readonly property real paneWidth: leftPaneContainer.width
    readonly property real dividerRight: directoryDivider.right

    function reloadTree() {
        navigationTree.reload()
    }

    function syncRoute(rootStarmapId, segmentsJson, routeKey) {
        navigationTree.syncRoute(rootStarmapId, segmentsJson, routeKey)
    }

    // ── 左栏：星图目录 ──
    Rectangle {
        id: leftPaneContainer
        // 展开/收起用 revealWidth 过渡宽度；内容随容器裁剪显示，收起到底后再隐藏，
        // 避免内容当帧消失、只剩空栏滑出。
        readonly property real targetRevealWidth:
            paneRoot.host && !paneRoot.host.embedded && !paneRoot.host.leftPaneCollapsed
                ? paneRoot.host.directoryDockWidth : 0
        property real revealWidth: targetRevealWidth
        visible: targetRevealWidth > 0 || revealWidth > 0.5
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: revealWidth
        Behavior on revealWidth {
            NumberAnimation {
                duration: motion.paneMs
                easing.type: Easing.OutCubic
            }
        }
        onWidthChanged: {
            if (paneRoot.host)
                paneRoot.host.reportRenderedPane("left", leftPaneContainer)
        }
        onVisibleChanged: {
            if (paneRoot.host)
                paneRoot.host.reportRenderedPane("left", leftPaneContainer)
        }
        color: "transparent"
        clip: true

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            StarMapNavigationTree {
                id: navigationTree
                Layout.fillWidth: true
                Layout.fillHeight: true
                dt: paneRoot.host ? paneRoot.host.dt : null
                starmapBackendRef: paneRoot.host ? paneRoot.host.starmapBackendRef : null
                treeBackendRef: paneRoot.host ? paneRoot.host.treeBackendRef : null
                workspaceRootStarmapId: paneRoot.canvas
                    ? (paneRoot.canvas.currentRoute.rootStarmapId
                        || (paneRoot.host ? paneRoot.host.starmapId : ""))
                    : (paneRoot.host ? paneRoot.host.starmapId : "")
                libraryProjectScopeJson: paneRoot.host && paneRoot.host.libraryProjectId !== ""
                    ? paneRoot.host.projectLibraryScopeJson : ""
                selectedObjectKey: paneRoot.canvas ? paneRoot.canvas.treeSelectionObjectKey : ""
                onBeforeTreeSnapshot: {
                    if (paneRoot.host)
                        paneRoot.host.primeWorkspaceEvents()
                }
                onRowsChanged: {
                    if (!paneRoot.host)
                        return
                    // 目录的根行已包含 Core 最新标题；只更新壳层显示，不重新打开画布。
                    var entry = navigationTree.rows[0]
                    if (entry && entry.starmapId === paneRoot.host.starmapId
                            && entry.title && entry.title !== paneRoot.host.starmapTitle)
                        paneRoot.host.rootStarmapTitleUpdated(entry.starmapId, entry.title)
                }
                onRouteActivated: function(rootStarmapId, segmentsJson, routeKey) {
                    if (paneRoot.host)
                        paneRoot.host.activateTreeRoute(rootStarmapId, segmentsJson, routeKey)
                }
                onObjectActivated: function(rootStarmapId, segmentsJson,
                                            kind, objectId, objectKey) {
                    if (paneRoot.canvas)
                        paneRoot.canvas.revealTreeObject(rootStarmapId, segmentsJson,
                                                         kind, objectId, objectKey)
                }
                onCreateObjectRequested: function(mode) {
                    if (paneRoot.host)
                        paneRoot.host.createObject(mode)
                }
                onRegisterAssetRequested: function(rowInfo, scopeJson) {
                    if (paneRoot.host)
                        paneRoot.host.registerTreeAsset(rowInfo, scopeJson)
                }
                onRenameRequested: function(rowInfo) {
                    if (paneRoot.host)
                        paneRoot.host.beginRenameTreeRow(rowInfo)
                }
                onDeleteRequested: function(rowInfo) {
                    if (paneRoot.host)
                        paneRoot.host.beginDeleteTreeRow(rowInfo)
                }
            }
        }
    }

    Item {
        id: directoryDivider
        anchors.left: leftPaneContainer.right
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        // 分隔条随左侧目录宽度比例收放，避免收起完成时跳掉整条宽度。
        width: leftPaneContainer.visible
            ? Math.round((paneRoot.host ? paneRoot.host.splitHandleWidth : 6)
                * Math.max(0, Math.min(1,
                    leftPaneContainer.revealWidth / Math.max(1,
                        paneRoot.host ? paneRoot.host.directoryDockWidth : 240))))
            : 0
        visible: width > 0

        Rectangle {
            anchors.centerIn: parent
            width: 1
            height: parent.height
            color: Kirigami.Theme.disabledTextColor
            opacity: 0.3
        }
    }
}
