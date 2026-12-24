import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt
    MotionTokens { id: motion }
    property string selectedTool: "tags"
    property bool isOpen: false
    property bool aiAvailable: false
    property bool aiEnabled: false
    property var annotationBackendRef: null
    property var searchBackendRef: null
    // Issue #1016：星图右栏复用写作区同一套 AI 会话。
    property var agentCliBackendRef: null
    property var agentRuntimeBackendRef: null
    property string workspaceProjectId: ""
    property string workspaceProjectTitle: ""
    property string aiContextLabel: ""
    // Issue #1028：AI 面板必须拿到真实根图 / 当前画布 / 路径，而不是展示标题。
    property string starmapRootId: ""
    property string starmapActiveId: ""
    property string starmapPathJson: "[]"
    property string starmapRouteKey: ""
    // Issue #1028：只有当前可见的星图 AI 面板才能更新共享 Runtime 的 scope。
    property bool scopeActive: false
    property string scopeOwner: ""
    property string projectId: ""
    property var targetRef: null
    property string targetLabel: ""
    property alias materialPanels: materialPane.data

    signal closeRequested()
    signal targetActivated(var target)
    signal linkPickerRequested(var sourceRef, var link)

    function refresh() {
        tagsPanel.refresh()
    }

    function refreshReferenceTitles() {
        if (tagsPanel.visible)
            tagsPanel.refreshReferenceTitles()
    }

    Component.onCompleted: {
        // TagsPanel 自身带有 visible 刷新与完成回调，这里只负责把初始可见面板
        // 直接摆到终态，避免与其内部处理互相覆盖。
        if (tagsPanel.visible) {
            tagsEnter.stop()
            tagsPanel.opacity = 1
            tagsShift.y = 0
        }
    }

    visible: isOpen
    clip: true
    color: Kirigami.Theme.alternateBackgroundColor

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 2.4
            Layout.leftMargin: Kirigami.Units.smallSpacing
            Layout.rightMargin: Kirigami.Units.smallSpacing
            Label {
                Layout.fillWidth: true
                text: root.selectedTool === "ai" ? qsTr("AI")
                      : root.selectedTool === "library" ? qsTr("素材库") : qsTr("标签与引用")
                font.bold: true
                elide: Text.ElideRight
            }
            ToolButton {
                icon.name: "window-close"
                icon.source: "qrc:/icons/starmap-close.svg"
                icon.color: Kirigami.Theme.textColor
                display: AbstractButton.IconOnly
                transformOrigin: Item.Center
                scale: down ? 0.96 : 1.0
                Behavior on scale {
                    NumberAnimation {
                        duration: motion.pressMs
                        easing.type: Easing.OutCubic
                    }
                }
                onClicked: root.closeRequested()
            }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Kirigami.Theme.disabledTextColor; opacity: 0.35 }

        ColumnLayout {
            id: materialPane
            visible: root.selectedTool === "library"
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0
            // 工具内容切换：由可见性变化触发 NumberAnimation 淡入 + 轻微下沉上移，
            // 不用 Behavior 驱动 opacity 0→1，避免反向切换时回头动画。
            opacity: 0
            transform: Translate { id: materialShift; y: 6 }
            onVisibleChanged: {
                if (visible) {
                    if (motion.menuMs > 0) {
                        materialEnter.restart()
                    } else {
                        opacity = 1
                        materialShift.y = 0
                    }
                } else {
                    materialEnter.stop()
                }
            }
            Component.onCompleted: {
                if (visible) {
                    materialEnter.stop()
                    opacity = 1
                    materialShift.y = 0
                }
            }
            ParallelAnimation {
                id: materialEnter
                NumberAnimation {
                    target: materialPane
                    property: "opacity"
                    from: 0
                    to: 1
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: materialShift
                    property: "y"
                    from: 6
                    to: 0
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
            }
        }

        TagsPanel {
            id: tagsPanel
            visible: root.selectedTool === "tags"
            Layout.fillWidth: true
            Layout.fillHeight: true
            opacity: 0
            transform: Translate { id: tagsShift; y: 6 }
            ParallelAnimation {
                id: tagsEnter
                NumberAnimation {
                    target: tagsPanel
                    property: "opacity"
                    from: 0
                    to: 1
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: tagsShift
                    property: "y"
                    from: 6
                    to: 0
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
            }
            Connections {
                target: tagsPanel
                function onVisibleChanged() {
                    if (tagsPanel.visible) {
                        if (motion.menuMs > 0) {
                            tagsEnter.restart()
                        } else {
                            tagsPanel.opacity = 1
                            tagsShift.y = 0
                        }
                    } else {
                        tagsEnter.stop()
                    }
                }
            }
            dt: root.dt
            annotationBackendRef: root.annotationBackendRef
            searchBackendRef: root.searchBackendRef
            projectId: root.projectId
            targetRef: root.targetRef
            targetLabel: root.targetLabel
            onTargetActivated: function(target) { root.targetActivated(target) }
            onLinkPickerRequested: function(sourceRef, link) { root.linkPickerRequested(sourceRef, link) }
        }

        AiToolPanel {
            id: aiPanel
            visible: root.selectedTool === "ai"
            Layout.fillWidth: true
            Layout.fillHeight: true
            opacity: 0
            transform: Translate { id: aiShift; y: 6 }
            onVisibleChanged: {
                if (visible) {
                    if (motion.menuMs > 0) {
                        aiEnter.restart()
                    } else {
                        opacity = 1
                        aiShift.y = 0
                    }
                } else {
                    aiEnter.stop()
                }
            }
            Component.onCompleted: {
                if (visible) {
                    aiEnter.stop()
                    opacity = 1
                    aiShift.y = 0
                }
            }
            ParallelAnimation {
                id: aiEnter
                NumberAnimation {
                    target: aiPanel
                    property: "opacity"
                    from: 0
                    to: 1
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: aiShift
                    property: "y"
                    from: 6
                    to: 0
                    duration: motion.menuMs
                    easing.type: Easing.OutCubic
                }
            }
            dt: root.dt
            agentCliBackendRef: root.agentCliBackendRef
            runtimeBackendRef: root.agentRuntimeBackendRef
            workspaceProjectId: root.workspaceProjectId
            workspaceProjectTitle: root.workspaceProjectTitle
            starmapRootId: root.starmapRootId
            starmapActiveId: root.starmapActiveId
            starmapPathJson: root.starmapPathJson
            starmapRouteKey: root.starmapRouteKey
            scopeActive: root.scopeActive
            scopeOwner: root.scopeOwner
            contextLabel: root.aiContextLabel
        }
    }
}
