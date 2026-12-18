// =============================================================================
// WritingStatusBar.qml — 写作页底部状态栏（Issue #829 手稿 / Issue #900 KDE 迁移）
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：正文列底部一条状态带，三段布局
//   左：本次平均「5,160 字/时」   中：写作进度   右：时间 + 本章字数
//
// 手稿基准（docs/ui/reference/widescreen/宽屏全打开.png、左右缩回.png）：
//   底部一行横贯「章节树右缘 ~ 工具面板左缘」，也就是只属于 Editor 这一列——
//   章节树、右侧工具面板、最右工具 rail 都不参与这条带子。
//   硬约束 6：这一行只放状态信息（速度 / 进度 / 时间 / 本章字数），不承担任何页面导航。
//
// 统计由 WritingWorkspace 提供。每日目标按当前作品从工作区后端读写。
//
// Issue #900：颜色 / 间距 / 字体走 Kirigami.Theme / Kirigami.Units / 系统字体，
// AppText 换成 Label。属性签名与注入数据全部保持不变。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    required property var dt

    // ── 注入的状态数据（全部由 WritingWorkspace 提供）──
    // 左段：本次打开应用以来的平均输入速度，由后端按整个会话计时。
    property var sessionCharsPerHour: null
    // 进度分子：Core「今日」汇总里的纯输入字数（getTodayWritingStatsSummaryObject）。
    // 「今天是哪一天」由 Core 的本地日历口径决定，端侧不拼日期。
    property int progressCurrent: 0
    property string projectId: ""
    property var workspaceBackendRef: null
    property int progressTarget: 2000

    function reloadGoal() {
        root.progressTarget = root.workspaceBackendRef && root.projectId.length > 0
            ? root.workspaceBackendRef.get_project_daily_writing_goal(root.projectId)
            : 2000
    }

    onProjectIdChanged: {
        goalDialog.close()
        reloadGoal()
    }
    onWorkspaceBackendRefChanged: {
        goalDialog.close()
        reloadGoal()
    }
    // 右段：HH:mm。WritingWorkspace 每分钟推一次，不在本组件里起定时器。
    property string clockText: ""
    // 右段：本章字数，由 Core 的 word_count 计算后经 WritingWorkspace 注入。
    property int chapterWordCount: 0
    // 是否已打开章节——未打开章节时不显示本章字数。
    property bool chapterOpen: false

    // 状态带高度跟手稿的细条比例；不跟 Core 的七角色走——手稿里它只是
    // Editor 列底部的一条信息带，不是任何一个角色，所以不占 Core bounds。
    // Issue #912：高度改为跟随默认字体实际高度 + KDE 间距，不再写死 28，
    // 桌面字号下状态栏文字与图标不再偏小。
    readonly property real barHeight: Math.max(Kirigami.Units.gridUnit * 1.6, statusMetrics.height + Kirigami.Units.smallSpacing * 2)

    implicitHeight: barHeight
    color: Kirigami.Theme.backgroundColor

    TextMetrics {
        id: statusMetrics
        font: Kirigami.Theme.defaultFont
        text: qsTr("00:00  字/时  0/2,000")
    }

    // 与正文纸面上缘呼应的一条分隔线。
    Rectangle {
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: 1
        color: Kirigami.Theme.disabledTextColor
        opacity: 0.3
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Kirigami.Units.largeSpacing
        anchors.rightMargin: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.smallSpacing

        // ── 左：写作速度 ──
        Label {
            objectName: "writingSessionAveragePace"
            text: root.sessionCharsPerHour === null
                ? qsTr("本次平均 —")
                : qsTr("本次平均 %1 字/时")
                    .arg(Math.round(root.sessionCharsPerHour).toLocaleString(Qt.locale(), "f", 0))
            ToolTip.text: qsTr("从本次打开应用起计算，包含停笔和切到其他窗口的时间")
            ToolTip.visible: paceHover.hovered
            ToolTip.delay: 500
            HoverHandler { id: paceHover }
            color: Kirigami.Theme.disabledTextColor
            Layout.alignment: Qt.AlignVCenter
        }

        Item { Layout.fillWidth: true }

        // ── 中：写作进度 ──
        ToolButton {
            objectName: "editDailyWritingGoal"
            visible: root.projectId.length > 0
            enabled: root.workspaceBackendRef !== null
            text: root.progressCurrent.toLocaleString(Qt.locale(), "f", 0)
                + "/" + root.progressTarget.toLocaleString(Qt.locale(), "f", 0)
            Accessible.name: qsTr("今日写作进度 %1，编辑本作品每日目标").arg(text)
            ToolTip.text: qsTr("编辑本作品每日目标")
            ToolTip.visible: hovered
            ToolTip.delay: 500
            Layout.alignment: Qt.AlignVCenter
            Layout.fillHeight: true
            onClicked: goalDialog.editGoal()
        }

        Item { Layout.fillWidth: true }

        // ── 右：时间 + 本章字数 ──
        RowLayout {
            spacing: Kirigami.Units.largeSpacing
            Layout.alignment: Qt.AlignVCenter

            Label {
                text: root.clockText
                color: Kirigami.Theme.disabledTextColor
                visible: root.clockText !== ""
            }

            Label {
                text: qsTr("本章 %1 字").arg(root.chapterWordCount.toLocaleString(Qt.locale(), "f", 0))
                color: Kirigami.Theme.disabledTextColor
                visible: root.chapterOpen
            }
        }
    }

    Dialog {
        id: goalDialog
        objectName: "dailyWritingGoalDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(parent ? parent.width : 360, 360)
        modal: true
        title: qsTr("每日写作目标")

        property string editingProjectId: ""
        property string saveError: ""

        function editGoal() {
            editingProjectId = root.projectId
            saveError = ""
            goalInput.text = String(root.progressTarget)
            open()
        }

        function saveGoal() {
            if (!goalInput.acceptableInput || !editingProjectId
                || editingProjectId !== root.projectId || !root.workspaceBackendRef)
                return
            if (!root.workspaceBackendRef.save_project_daily_writing_goal(
                    editingProjectId, Number(goalInput.text))) {
                saveError = qsTr("保存每日目标失败，请重试。")
                return
            }
            root.reloadGoal()
            accept()
        }

        onOpened: {
            goalInput.forceActiveFocus()
            goalInput.selectAll()
        }

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            Label {
                text: qsTr("本作品每日目标（字）")
                Layout.fillWidth: true
                wrapMode: Text.Wrap
            }
            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: goalInput
                objectName: "dailyWritingGoalInput"
                Accessible.name: qsTr("本作品每日目标（字）")
                Layout.fillWidth: true
                inputMethodHints: Qt.ImhDigitsOnly
                validator: RegularExpressionValidator { regularExpression: /[1-9][0-9]{0,5}/ }
                onAccepted: goalDialog.saveGoal()
                RoundedTextSelection {
                    target: parent
                }
            }
            Label {
                objectName: "dailyWritingGoalSaveError"
                text: goalDialog.saveError
                visible: text.length > 0
                color: Kirigami.Theme.negativeTextColor
                Layout.fillWidth: true
                wrapMode: Text.Wrap
            }
        }

        footer: DialogButtonBox {
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                objectName: "dailyWritingGoalSave"
                text: qsTr("保存")
                highlighted: true
                enabled: goalInput.acceptableInput
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: goalDialog.saveGoal()
            }
        }
    }

}
