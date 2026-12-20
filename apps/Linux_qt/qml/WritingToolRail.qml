// =============================================================================
// WritingToolRail.qml — 写作区最右竖向工具栏（Core 的 ToolRail 角色 / Issue #900 KDE）
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：选工具，以及请求缩回右栏（只缩回工具轨本身，工具内容面板保持原样）。
// 约束（Issue #825）：
//   - 工具内容在 WritingWorkspace 里的 RightDrawer（ToolPane），rail 不持有内容状态；
//   - 顶部工具条带的 ToolbarTrailing 同步 / 搜索 / 设置不搬到这里；
//   - Issue #829：手稿把最右 rail 固定为“星图 / AI / 校对”；冲突只在确有冲突时追加；
//   - 只发信号，由 WritingWorkspace 单向写 selectedTool，避免双向写 binding。
// Issue #1014：rail 固定 56vp，作为右侧容器内的纯子项，不再单独拥有
//   折叠状态；缩回只收起工具轨，已经展开的 RightDrawer 内容继续留在屏幕上。
//
// Issue #900：自绘 Rectangle 工具项换成 Breeze Controls.ItemDelegate
//   （自带 hover / 选中态），缩回按钮用 Breeze go-next 图标，
//   颜色 / 间距走 Kirigami.Theme / Kirigami.Units。tools 模型与所有信号保持不变。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt

    MotionTokens { id: motion }

    // Core 给 ToolRail 的宽度（由 WritingWorkspace 从 workbench plan 注入）。
    property real railWidth: 56
    // 底部需要让出的高度（写作区传状态栏高度，让缩回钮与伸出钮停在同一位置）。
    property real bottomInset: 0
    property bool hasConflicts: false
    // 当前章节存在未处理的校对建议时，校对入口的指示条改用错误色并持续显示，
    // 不随是否选中该工具而消失。
    property bool hasCorrections: false
    // 当前选中的工具 key（"" = 工具 pane 收起）。单向输入，由 WritingWorkspace 写。
    property string selectedTool: ""

    // Issue #1003：统一标签作为常驻写作入口，星图 / AI / 校对入口保持不变。
    // 冲突属于运行时异常入口，只在确实存在冲突时追加到下面。
    // Issue #1014：AI 入口始终可用；即使本机没有 Agent CLI，也先打开
    // Agent 管理面板，不伪造聊天内容。
    readonly property var tools: {
        var list = [
            { key: "starmap", label: qsTr("星图"), icon: "view-grid", enabled: true },
            { key: "tags", label: qsTr("标签"), icon: "tag", enabled: true },
            { key: "ai", label: qsTr("AI"), enabled: true },
            { key: "correction", label: qsTr("校对"), icon: "tools-check-spelling", enabled: true }
        ]
        if (root.hasConflicts) {
            list.push({ key: "conflict", label: qsTr("冲突"), icon: "dialog-warning" })
        }
        return list
    }

    signal toolRequested(string toolKey)
    signal hideRequested()

    color: Kirigami.Theme.alternateBackgroundColor

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: Kirigami.Units.smallSpacing
        anchors.bottomMargin: Kirigami.Units.smallSpacing + root.bottomInset
        spacing: Kirigami.Units.smallSpacing

        // ── 工具入口 ──
        Repeater {
            model: root.tools

            ItemDelegate {
                id: toolDelegate
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Math.round(root.railWidth - Kirigami.Units.smallSpacing)
                // Issue #912：工具入口高度改为按内容（图标 + 文字）派生，
                // 不再写死 44，桌面字号下星图/AI 入口不再偏小。
                Layout.preferredHeight: Math.max(Kirigami.Units.gridUnit * 2.4, implicitHeight)
                text: modelData.label
                highlighted: root.selectedTool === modelData.key
                enabled: modelData.enabled !== false
                scale: pressed ? 0.97 : 1.0
                Behavior on scale {
                    NumberAnimation {
                        duration: motion.menuMs
                        easing.type: Easing.OutCubic
                    }
                }
                // Issue #835 评论 6020221770: disabled 入口（如 AI）降 opacity，
                // 保留 rail 位置但不诱导点击。
                opacity: modelData.enabled !== false ? 1.0 : 0.4

                Rectangle {
                    anchors.left: parent.left
                    anchors.leftMargin: Kirigami.Units.smallSpacing / 2
                    anchors.verticalCenter: parent.verticalCenter
                    width: Kirigami.Units.smallSpacing / 2
                    height: Kirigami.Units.gridUnit * 1.5
                    radius: width / 2
                    readonly property bool correctionAlert:
                        modelData.key === "correction" && root.hasCorrections
                    color: correctionAlert ? Kirigami.Theme.negativeTextColor
                                           : Kirigami.Theme.highlightColor
                    opacity: root.selectedTool === modelData.key || correctionAlert ? 1.0 : 0.0
                    Behavior on opacity {
                        NumberAnimation {
                            duration: motion.paneMs
                            easing.type: Easing.OutCubic
                        }
                    }
                }

                ToolTip.visible: hovered
                ToolTip.text: modelData.label

                icon.name: modelData.icon || "tools-wizard"
                icon.width: Kirigami.Units.iconSizes.smallMedium
                icon.height: Kirigami.Units.iconSizes.smallMedium
                display: AbstractButton.TextUnderIcon

                onClicked: root.toolRequested(modelData.key)
            }
        }

        Item { Layout.fillHeight: true }

        // ── 缩回右栏（只收起工具轨，已展开的工具内容面板保持原样） ──
        ToolButton {
            objectName: "writingToolRailHide"
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Math.round(root.railWidth - Kirigami.Units.smallSpacing)
            Layout.preferredHeight: Math.max(Kirigami.Units.gridUnit * 2.4, implicitHeight)
            flat: true
            icon.name: "go-next"
            icon.source: "qrc:/icons/starmap-chevron-right.svg"
            icon.color: Kirigami.Theme.textColor
            icon.width: Kirigami.Units.iconSizes.smallMedium
            icon.height: Kirigami.Units.iconSizes.smallMedium
            display: AbstractButton.IconOnly

            ToolTip.visible: hovered
            text: qsTr("隐藏右侧工具栏")
            ToolTip.text: text

            onClicked: root.hideRequested()
        }
    }
}
