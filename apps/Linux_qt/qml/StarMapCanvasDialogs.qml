// =============================================================================
// StarMapCanvasDialogs.qml — 星图画布的重命名 / 新建 / 内部链接弹窗
// =============================================================================
//
// 从 StarMapCanvas.qml 抽出的三个弹窗。菜单归属、dt/主题色、交互状态机仍由宿主
// StarMapCanvas 持有，本文件只负责弹窗视觉与输入收集；创建坐标与弹窗状态保存在
// 本组件内，提交时仍调用宿主活动画布的 GraphController 方法。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: dialogsRoot
    property var host: null

    readonly property var dt: host ? host.dt : null
    readonly property color _card: host ? host._card : "transparent"
    readonly property color _border: host ? host._border : "transparent"
    readonly property color _accent: host ? host._accent : "transparent"
    readonly property color _accentHover: host ? host._accentHover : "transparent"
    readonly property color _dangerContainer: host ? host._dangerContainer : "transparent"
    readonly property color _surfaceContainer: host ? host._surfaceContainer : "transparent"
    readonly property int _radiusXs: host ? host._radiusXs : 0
    readonly property int _dialogRadius: host ? host._dialogRadius : 0
    readonly property color _scrimOverlay: host ? host._scrimOverlay : "transparent"

    readonly property var menuOwnerContent: host ? host.menuOwnerContent : null
    readonly property var interaction: host ? host.sharedInteraction : null

    property string createMode: ""      // "node" / "starmap"
    property real contextMenuSceneX: 0
    property real contextMenuSceneY: 0

    function openCreate(mode, sceneX, sceneY) {
        createDialog.open(mode, sceneX, sceneY)
    }

    function openRename(type, id) {
        renameDialog.open(type, id)
    }

    function openLink(kind, id, owner, sourcePath) {
        linkDialog.open(kind, id, owner, sourcePath)
    }

    // Issue #796 评论 5886483653: 弹窗改 Qt Quick Controls Popup。
    MotionPopup {
        id: renameDialog
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        width: 300
        // 高度按标题 + 输入框 + 按钮行的实际隐式高度加上下边距计算；
        // 固定 160 在 20 边距和当前字号下装不下，按钮行会被挤到圆角底边外。
        height: renameDialogLayout.implicitHeight + 40
        anchors.centerIn: Overlay.overlay
        Overlay.modal: Rectangle { color: _scrimOverlay }
        background: Rectangle {
            color: _card
            border.color: _border
            border.width: 1.5
            radius: _dialogRadius
        }

        property string targetType: "" // "edge" / "embed"
        property string targetId: ""
        property string targetRouteKey: ""
        property var targetSnapshot: null
        property string initialText: ""

        ColumnLayout {
            id: renameDialogLayout
            anchors.fill: parent
            anchors.margins: 20
            spacing: 16

            Label {
                text: renameDialog.targetType === "embed" ? qsTr("修改子星图名称")
                     : qsTr("修改连线标签")
                font.pointSize: dt.fontLgPt
                font.bold: true
                color: Kirigami.Theme.textColor
            }

            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: renameInput
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                color: Kirigami.Theme.textColor
                font.pointSize: dt.bodyPt
                focus: renameDialog.visible
                text: renameDialog.initialText

                background: Rectangle {
                    color: _surfaceContainer
                    border.color: renameInput.activeFocus ? _accent : _border
                    border.width: 1.5
                    radius: _radiusXs
                }

                Keys.onReturnPressed: renameDialog.confirm()
                Keys.onEscapePressed: renameDialog.close()
                RoundedTextSelection {
                    target: parent
                }
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 12

                Button {
                    id: cancelBtn
                    text: qsTr("取消")
                    onClicked: renameDialog.close()
                    contentItem: Label {
                        text: cancelBtn.text
                        color: Kirigami.Theme.disabledTextColor
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: cancelBtn.hovered ? _surfaceContainer : "transparent"
                        border.color: _border
                        radius: _radiusXs
                    }
                }

                Button {
                    id: confirmBtn
                    text: qsTr("确定")
                    onClicked: renameDialog.confirm()
                    contentItem: Label {
                        text: confirmBtn.text
                        color: Kirigami.Theme.highlightedTextColor
                        font.bold: true
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: confirmBtn.hovered ? _accentHover : _accent
                        radius: _radiusXs
                    }
                }
            }
        }

        function open(type, id) {
            // 文本与版本取自同一份模型。弹窗期间的外部修改由 Core 版本检查拦住。
            var snapshot = menuOwnerContent && menuOwnerContent.labelEditSnapshot(type, id)
            if (!snapshot)
                return
            targetType = type
            targetId = id
            targetRouteKey = menuOwnerContent.scenePathKey
            targetSnapshot = snapshot
            initialText = snapshot.label
            renameInput.text = initialText
            visible = true
            renameInput.forceActiveFocus()
        }

        function close() {
            visible = false
        }

        function confirm() {
            // Issue #822: 连线标签和子星图名称仍然用这个弹窗；
            // 节点标题已改为节点内联编辑，不再走这里。
            if (!menuOwnerContent || menuOwnerContent.scenePathKey !== targetRouteKey) {
                close()
                return
            }
            var patch = Object.assign({}, targetSnapshot, { label: renameInput.text })
            if (targetType === "edge") {
                menuOwnerContent.updateEdgeLabel(targetId, patch)
            } else if (targetType === "embed") {
                menuOwnerContent.updateEmbedLabel(targetId, patch)
            }
            close()
        }
    }

    // Issue #793 评论 5884923277: 新建节点/子星图 Dialog
    MotionPopup {
        id: createDialog
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        objectName: "starMapCreatePopup"
        width: createMode === "node" ? 420 : 300
        // 子星图模式没有正文区，按标题 + 输入框 + 按钮行的隐式高度加上下边距；
        // 节点模式保留正文滚动区所需的固定高度。
        height: createMode === "node" ? 276 : createDialogLayout.implicitHeight + 40
        anchors.centerIn: Overlay.overlay
        Overlay.modal: Rectangle { color: _scrimOverlay }
        background: Rectangle {
            color: _card
            border.color: _border
            border.width: 1.5
            radius: _dialogRadius
        }

        ColumnLayout {
            id: createDialogLayout
            anchors.fill: parent
            anchors.margins: 20
            spacing: 16

            Label {
                text: createMode === "starmap" ? qsTr("新建子星图") : qsTr("新建节点")
                font.pointSize: dt.fontLgPt
                font.bold: true
                color: Kirigami.Theme.textColor
            }

            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: createInput
                objectName: "starMapNodeCreateName"
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                color: Kirigami.Theme.textColor
                font.pointSize: dt.bodyPt
                placeholderText: qsTr("名称")
                focus: createDialog.visible
                text: ""

                background: Rectangle {
                    color: _surfaceContainer
                    border.color: createInput.activeFocus ? _accent : _border
                    border.width: 1.5
                    radius: _radiusXs
                }

                Keys.onReturnPressed: createDialog.confirm()
                Keys.onEscapePressed: createDialog.close()
                RoundedTextSelection {
                    target: parent
                }
            }

            ScrollView {
                visible: createMode === "node"
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                clip: true

                TextArea {
                    selectionColor: "transparent"
                    selectedTextColor: color
                    id: createBody
                    objectName: "starMapNodeCreateBody"
                    wrapMode: TextEdit.Wrap
                    placeholderText: qsTr("节点正文（可选）")
                    RoundedTextSelection {
                        target: parent
                    }
                }
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 12

                Button {
                    id: createCancelBtn
                    text: qsTr("取消")
                    onClicked: createDialog.close()
                    contentItem: Label {
                        text: createCancelBtn.text
                        color: Kirigami.Theme.disabledTextColor
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: createCancelBtn.hovered ? _surfaceContainer : "transparent"
                        border.color: _border
                        radius: _radiusXs
                    }
                }

                Button {
                    id: createConfirmBtn
                    text: qsTr("确定")
                    onClicked: createDialog.confirm()
                    contentItem: Label {
                        text: createConfirmBtn.text
                        color: Kirigami.Theme.highlightedTextColor
                        font.bold: true
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: createConfirmBtn.hovered ? _accentHover : _accent
                        radius: _radiusXs
                    }
                }
            }
        }

        function open(mode, sceneX, sceneY) {
            createMode = mode
            contextMenuSceneX = sceneX
            contextMenuSceneY = sceneY
            createInput.text = ""
            createBody.text = ""
            visible = true
            createInput.forceActiveFocus()
        }

        function close() {
            visible = false
        }

        function confirm() {
            var name = createInput.text.trim()
            if (name.length === 0 || !menuOwnerContent) {
                close()
                return
            }
            // Issue #929：归属画布自己按 world 坐标新建；活动画布是无限画布，
            // 不做圆内安全区 clamp。
            if (createMode === "node") {
                if (!menuOwnerContent.createNodeWithName(name, contextMenuSceneX, contextMenuSceneY,
                        "Note", createBody.text.trim()))
                    return
            } else if (createMode === "starmap")
                menuOwnerContent.createSubStarmapWithName(name, contextMenuSceneX, contextMenuSceneY)
            close()
            // 结构刷新由 GraphController 在真实持久化成功后发出的
            // structureChanged 统一触发，失败时不误报。
        }
    }

    // ---------------------------------------------------------------------------
    // Issue #834：内部链接弹窗（StarMapLink，内部跳转）。
    // 列出该 source 已有的内部链接，可删除；"选择目标"进入 linkArmed，
    // 下一次点 node/embed 是 target（不填 URI，不是外部超链接）。
    // ---------------------------------------------------------------------------
    MotionPopup {
        id: linkDialog
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        width: 360
        height: 320
        anchors.centerIn: Overlay.overlay
        Overlay.modal: Rectangle { color: _scrimOverlay }
        background: Rectangle {
            color: _card
            border.color: _border
            border.width: 1.5
            radius: _dialogRadius
        }

        property string sourceKind: ""    // "node" / "embed"
        property string sourceId: ""
        // 命中层 StarMapActiveScene
        property var sourceOwner: null
        property var sourcePath: null     // StarMapTargetPathDto
        // 已有内部链接列表
        property var linkItems: []

        function refreshItems() {
            if (sourceOwner && sourcePath)
                linkItems = sourceOwner.listLinksForSource(sourcePath)
            else
                linkItems = []
        }

        // target 路径摘要：node 显示 nodeId，starmap(embed) 显示"子星图"。
        function targetSummary(item) {
            var link = item && item.link ? item.link : null
            if (!link || !link.target)
                return ""
            var t = link.target.target
            if (!t)
                return ""
            return t.type === "node" ? (t.nodeId || "") : qsTr("子星图")
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 20
            spacing: 12

            Label {
                text: qsTr("内部链接")
                font.pointSize: dt.fontLgPt
                font.bold: true
                color: Kirigami.Theme.textColor
            }

            Label {
                text: linkDialog.linkItems.length > 0
                      ? qsTr("已链接到：")
                      : qsTr("尚无内部链接，选择目标开始建立。")
                color: Kirigami.Theme.disabledTextColor
                font.pointSize: dt.labelPt
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
            }

            // 已有链接列表（每条：摘要 + 删除按钮）
            ListView {
                id: linkList
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: linkDialog.linkItems
                spacing: 6
                delegate: RowLayout {
                    width: linkList.width
                    spacing: 8

                    Label {
                        Layout.fillWidth: true
                        text: linkDialog.targetSummary(modelData)
                                + (modelData.link.label ? "（" + modelData.link.label + "）" : "")
                        color: Kirigami.Theme.textColor
                        font.pointSize: dt.bodyPt
                        elide: Text.ElideRight
                    }

                    Button {
                        id: linkReassignBtn
                        text: qsTr("重新指定")
                        onClicked: {
                            // 重新指定这条 Link 的 target：进入 linkArmed 并记住
                            // existingLinkId + oldHostOwner，选新 target 后 finishLink
                            // 走 update。
                            if (modelData.hostOwner && modelData.link.linkId) {
                                interaction.beginLinkArmed(
                                        linkDialog.sourceKind,
                                        linkDialog.sourceId,
                                        linkDialog.sourcePath,
                                        linkDialog.sourceOwner.scenePathKey,
                                        modelData.link.linkId,
                                        modelData.hostOwner,
                                        modelData.link.label || "")
                                linkDialog.close()
                            }
                        }
                        contentItem: Label {
                            text: linkReassignBtn.text
                            color: Kirigami.Theme.disabledTextColor
                            font.pointSize: dt.labelPt
                        }
                        background: Rectangle {
                            color: linkReassignBtn.hovered ? _surfaceContainer : "transparent"
                            border.color: _border
                            radius: _radiusXs
                        }
                    }

                    Button {
                        id: linkDelBtn
                        text: qsTr("删除")
                        onClicked: {
                            // 删除必须调这条 Link 自己的 hostOwner.deleteLink，
                            // 不能固定 sourceOwner。
                            if (modelData.hostOwner && modelData.link.linkId) {
                                modelData.hostOwner.deleteLink(modelData.link.linkId)
                                linkDialog.refreshItems()
                            }
                        }
                        contentItem: Label {
                            text: linkDelBtn.text
                            color: Kirigami.Theme.negativeTextColor
                            font.pointSize: dt.labelPt
                        }
                        background: Rectangle {
                            color: linkDelBtn.hovered ? _dangerContainer : "transparent"
                            border.color: _border
                            radius: _radiusXs
                        }
                    }
                }
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 12

                Button {
                    id: linkCancelBtn
                    text: qsTr("取消")
                    onClicked: linkDialog.close()
                    contentItem: Label {
                        text: linkCancelBtn.text
                        color: Kirigami.Theme.disabledTextColor
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: linkCancelBtn.hovered ? _surfaceContainer : "transparent"
                        border.color: _border
                        radius: _radiusXs
                    }
                }

                Button {
                    id: linkPickTargetBtn
                    text: qsTr("选择目标")
                    onClicked: {
                        // 关闭弹窗，进入 linkArmed：下一次点 node/embed 是 target。
                        if (linkDialog.sourceOwner && linkDialog.sourcePath) {
                            interaction.beginLinkArmed(linkDialog.sourceKind,
                                    linkDialog.sourceId, linkDialog.sourcePath,
                                    linkDialog.sourceOwner.scenePathKey)
                        }
                        linkDialog.close()
                    }
                    contentItem: Label {
                        text: linkPickTargetBtn.text
                        color: Kirigami.Theme.highlightedTextColor
                        font.bold: true
                        font.pointSize: dt.labelPt
                    }
                    background: Rectangle {
                        color: linkPickTargetBtn.hovered ? _accentHover : _accent
                        radius: _radiusXs
                    }
                }
            }
        }

        function open(kind, id, owner, sourcePath) {
            sourceKind = kind
            sourceId = id
            sourceOwner = owner
            linkDialog.sourcePath = sourcePath
            refreshItems()
            visible = true
        }

        function close() {
            visible = false
        }
    }
}
