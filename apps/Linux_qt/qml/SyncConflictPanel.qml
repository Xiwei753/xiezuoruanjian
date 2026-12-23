// =============================================================================
// SyncConflictPanel.qml — 同步冲突解决面板
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：展示本地/远端冲突正文并排只读预览，提供三个解决动作。
// 约束：
//   - 纯 UI 组件，所有数据通过 SyncBackend QML 方法调用 Core API 拿。
//   - 不自己拼磁盘路径读 conflicts.json。
//   - 关闭只收起侧栏（发 closeRequested），冲突仍保留。
//   - 本地/远端正文始终并排；可用宽度不足时只滚动这块对照区域。
//   - RemoteDeleted 时远端区域显示"远端已删除此文件"，不伪造空字符串。
// Issue #900：视觉迁移到 Breeze/Kirigami —— 自制按钮/胶囊改为 Controls.Button /
// Controls.ToolButton，文字统一 Controls.Label，颜色/间距走
// Kirigami.Theme.* / Kirigami.Units.*，不再消费 DesignTokens M3 字段。
// 公开 API（属性、信号、函数、backend 调用）保持不变。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    // 调用方仍注入根 dt（保持公开 API 与构建期约定），内部不再消费其 M3 字段。
    required property var dt
    // SyncBackend 引用，用于调用 load_sync_conflict_preview / resolve_*。
    property var syncBackendRef: null
    // 当前项目 ID（由 WritingWorkspace.workspaceProjectId 传入）。
    property string projectId: ""
    // Issue #902 第二十轮：同步 target 类型（"app"/"project"），决定 Core API 的 target_kind。
    // App 冲突 projectId 为空字符串，不能靠 projectId 判空禁用面板。
    property string targetKind: "project"
    // Issue #770 评论 5842877986: 冲突列表由外部（WritingWorkspace.syncConflicts）传入，
    // 面板不再自己调 list_sync_conflicts 维护第二份缓存。
    required property var conflicts
    // 外部请求选中的冲突路径（单向输入，绝不在组件内部赋值）。
    property string requestedConflictPath: ""
    // 面板内部当前选中的冲突路径（上一条/下一条、解决后选下一条只改这个）。
    property string selectedConflictPath: ""

    // 关闭只收起侧栏，冲突仍保留。
    signal closeRequested()
    // 冲突被解决后发出，通知外部刷新（RightDrawer/WritingWorkspace 可据此重载列表）。
    signal conflictsResolved()

    // 高度或宽度不足以容纳完整的桌面操作行时，三项动作收进同一个 Controls.Menu。
    // Issue #900：_sp8 原取自 M3 DesignTokens，KDE 化后改用 Kirigami.Units.smallSpacing。
    readonly property real _horizontalFooterHeight: 56                   // 桌面单行横排 Footer
    readonly property real _oneRowFooterHeight: 44                       // 紧凑 Footer：单按钮 + 上下边距
    readonly property real _compactFooterWidth: 420
    readonly property real _headerHeight: 48
    readonly property real _dividerHeight: 1
    // 对照区最小可读高度；左右正文列会在宽度不足时水平滚动。
    readonly property real _minContentHeight: 80
    readonly property real _fullModeMinHeight: root._headerHeight + root._dividerHeight
                                               + root._minContentHeight + root._dividerHeight
                                               + root._horizontalFooterHeight
    readonly property bool _isCompactFooter: root.height < root._fullModeMinHeight
                                             || root.width < root._compactFooterWidth

    // ── 内部状态 ──
    // load_sync_conflict_preview 返回的预览对象（{ path, kind, createdAt, localContent, remoteContent, remoteDeleted }）。
    property var preview: null
    property bool previewFailed: false
    property string resolutionError: ""
    // 当前冲突在 conflicts 数组中的索引。
    property int currentIndex: 0
    property bool loading: false
    readonly property bool chapterPreviewAvailable: root.targetKind === "project"
        && /^volumes\/[^/]+\/chapters\/[^/]+\/chapter\.md$/.test(root.selectedConflictPath)
    readonly property bool remoteTextAvailable: !!root.preview
        && typeof root.preview.remoteContent === "string"
    readonly property bool remoteDeleted: Boolean((root.preview && root.preview.remoteDeleted === true)
        || (root.conflicts && root.conflicts[root.currentIndex]
            && root.conflicts[root.currentIndex].kind === "remote_deleted"))
    color: "transparent"

    // ── 数据加载 ──

    function loadPreview() {
        root.preview = null;
        root.previewFailed = false;
        if (!root.syncBackendRef || !root.chapterPreviewAvailable) return;

        var raw = root.syncBackendRef.load_sync_conflict_preview(root.targetKind, root.projectId, root.selectedConflictPath);
        var resp;
        try { resp = JSON.parse(raw); } catch (e) { resp = null; }
        if (resp && resp.success && resp.data && resp.data.preview) {
            root.preview = resp.data.preview;
        } else {
            root.previewFailed = true;
        }
    }

    function resolutionFailureMessage(messageKey) {
        // 只消费已知的错误键，不把 Core 原始路径、数据或诊断直接展示出来。
        switch (messageKey) {
        case "error.io":
            return qsTr("无法处理冲突：文件读写失败。请检查工作区权限和磁盘状态。");
        case "error.chapter_version_conflict":
            return qsTr("章节内容已变化。请重新打开冲突后再试。");
        default:
            return qsTr("无法处理此冲突。请重新打开冲突后再试。");
        }
    }

    function resolveAction(action) {
        if (!root.syncBackendRef || !root.selectedConflictPath) return;
        var raw;
        if (action === "keep_local") {
            raw = root.syncBackendRef.resolve_conflict_keep_local(root.targetKind, root.projectId, root.selectedConflictPath);
        } else if (action === "take_remote") {
            raw = root.syncBackendRef.resolve_conflict_take_remote(root.targetKind, root.projectId, root.selectedConflictPath);
        } else if (action === "mark_merged") {
            raw = root.syncBackendRef.resolve_conflict_mark_merged(root.targetKind, root.projectId, root.selectedConflictPath);
        } else {
            return;
        }
        var resp;
        try { resp = JSON.parse(raw); } catch (e) { resp = null; }
        if (resp && resp.success) {
            // Issue #770 评论 5842877986: 解决后不再自己 reloadConflicts，
            // 只发 conflictsResolved() 信号让外部（WritingWorkspace）刷新 syncConflicts。
            // 外部刷新后 conflicts 变化会触发 onConflictsChanged 重新选择索引。
            root.resolutionError = "";
            root.conflictsResolved();
        } else {
            root.resolutionError = resolutionFailureMessage(resp ? resp.messageKey : "");
        }
    }

    function selectIndex(idx) {
        if (idx < 0 || idx >= root.conflicts.length) return;
        root.currentIndex = idx;
        root.selectedConflictPath = root.conflicts[idx].localPath || "";
        loadPreview();
    }

    // Issue #770 评论 5842877986: 当外部 conflicts 或 requestedConflictPath 变化时，
    // 重新选择索引并加载 preview。如果 requestedConflictPath 在 conflicts 里找到就选它，
    // 否则选第一个。这是面板唯一的选择入口，不在内部调 list_sync_conflicts。
    function reselectFromConflicts() {
        var conflicts = root.conflicts || [];
        var found = -1;
        if (root.requestedConflictPath) {
            for (var i = 0; i < conflicts.length; i++) {
                if (conflicts[i].localPath === root.requestedConflictPath) {
                    found = i;
                    break;
                }
            }
        }
        if (found >= 0) {
            root.currentIndex = found;
            root.selectedConflictPath = conflicts[found].localPath || "";
        } else if (conflicts.length > 0) {
            root.currentIndex = 0;
            root.selectedConflictPath = conflicts[0].localPath || "";
        } else {
            root.currentIndex = 0;
            root.selectedConflictPath = "";
            root.preview = null;
            root.previewFailed = false;
            return;
        }
        loadPreview();
    }

    onSelectedConflictPathChanged: root.resolutionError = ""
    onConflictsChanged: root.reselectFromConflicts()
    onRequestedConflictPathChanged: root.reselectFromConflicts()
    onProjectIdChanged: {
        // Issue #770 评论 5842877986: 切换作品后冲突列表由外部统一刷新，
        // 面板只清理 preview，不再自己调 list_sync_conflicts。
        root.preview = null;
        root.previewFailed = false;
        root.resolutionError = "";
    }
    Component.onCompleted: root.reselectFromConflicts()

    // ── 布局 ──

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // ── Header：文件名 + 第几个/共几个 + 关闭 ──
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 2
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                Layout.fillWidth: true
                text: !root.selectedConflictPath ? qsTr("无冲突")
                    : typeof window !== "undefined" && typeof window.syncConflictLabel === "function"
                        ? window.syncConflictLabel(root.projectId, root.selectedConflictPath, root.currentIndex + 1)
                        : qsTr("文件冲突 %1").arg(root.currentIndex + 1)
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
                font.bold: true
                elide: Text.ElideMiddle
            }

            Controls.Label {
                Layout.alignment: Qt.AlignVCenter
                visible: root.conflicts.length > 0
                text: (root.currentIndex + 1) + " / " + root.conflicts.length
                color: Kirigami.Theme.disabledTextColor
            }

            // 关闭按钮 — 只收起侧栏，冲突仍保留。
            Controls.ToolButton {
                icon.name: "dialog-close"
                text: qsTr("关闭")
                display: Controls.AbstractButton.IconOnly
                onClicked: root.closeRequested()
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Kirigami.Theme.disabledTextColor
        }

        // ── Content：本地/远端预览 ──
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            // 空状态：无冲突。
            ColumnLayout {
                anchors.centerIn: parent
                spacing: Kirigami.Units.largeSpacing
                visible: root.conflicts.length === 0 && !root.loading

                Kirigami.Icon {
                    Layout.alignment: Qt.AlignHCenter
                    source: "dialog-ok"
                    implicitWidth: Kirigami.Units.iconSizes.huge
                    implicitHeight: Kirigami.Units.iconSizes.huge
                }
                Controls.Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("没有未解决的冲突")
                    color: Kirigami.Theme.textColor
                    font.bold: true
                }
            }

            // 加载中。
            Controls.Label {
                anchors.centerIn: parent
                visible: root.loading
                text: qsTr("加载中…")
                color: Kirigami.Theme.disabledTextColor
            }

            // 有冲突时展示预览。
            Item {
                anchors.fill: parent
                visible: root.conflicts.length > 0 && !root.loading

                Controls.Label {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.largeSpacing * 2
                    visible: !root.chapterPreviewAvailable
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: root.remoteDeleted
                        ? qsTr("远端已删除这项数据。你可以保留本地版本，或接受远端删除。")
                        : qsTr("这项数据不提供正文预览。请选择保留本地版本或采用远端版本。")
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.max(0, parent.width - Kirigami.Units.largeSpacing * 2)
                    visible: root.chapterPreviewAvailable && root.previewFailed

                    Controls.Label {
                        objectName: "conflictPreviewFailure"
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: qsTr("无法读取正文对照。请重试后再选择版本。")
                        color: Kirigami.Theme.negativeTextColor
                    }

                    Controls.Button {
                        objectName: "retryConflictPreview"
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("重试")
                        onClicked: root.loadPreview()
                    }
                }

                // 章节正文的本地与远端始终并排；不显示内部数据的原始内容。
                Flickable {
                    id: comparisonFlick
                    anchors.fill: parent
                    visible: root.chapterPreviewAvailable && root.preview !== null
                    clip: true
                    acceptedButtons: Qt.NoButton
                    contentWidth: Math.max(width, sideBySide.implicitWidth + Kirigami.Units.smallSpacing * 2)
                    contentHeight: height
                    boundsBehavior: Flickable.StopAtBounds
                    Controls.ScrollBar.horizontal: Controls.ScrollBar {
                        policy: comparisonFlick.contentWidth > comparisonFlick.width
                                ? Controls.ScrollBar.AsNeeded : Controls.ScrollBar.AlwaysOff
                    }

                    RowLayout {
                        id: sideBySide
                        x: Kirigami.Units.smallSpacing
                        y: Kirigami.Units.smallSpacing
                        width: Math.max(comparisonFlick.width - Kirigami.Units.smallSpacing * 2,
                                        implicitWidth)
                        height: Math.max(0, comparisonFlick.height - Kirigami.Units.smallSpacing * 2)
                        spacing: Kirigami.Units.smallSpacing

                        // 本地正文
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.minimumWidth: Kirigami.Units.gridUnit * 12
                            spacing: Kirigami.Units.smallSpacing

                            Controls.Label {
                                text: qsTr("本地")
                                color: Kirigami.Theme.disabledTextColor
                                font.bold: true
                            }

                            Controls.ScrollView {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                clip: true
                                // Issue #782 评论 5855709706: 桌面鼠标左键不能按住空白处拖页面。
                                Component.onCompleted: {
                                    if (contentItem) contentItem.acceptedButtons = Qt.NoButton
                                }

                                Controls.TextArea {
                                    selectionColor: "transparent"
                                    selectedTextColor: color
                                    readOnly: true
                                    text: root.preview ? (root.preview.localContent || "") : ""
                                    color: Kirigami.Theme.textColor
                                    wrapMode: TextEdit.Wrap
                                    background: Rectangle {
                                        color: Kirigami.Theme.backgroundColor
                                        border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
                                        border.width: 1
                                        radius: Kirigami.Units.smallSpacing
                                    }
                                    RoundedTextSelection {
                                        target: parent
                                    }
                                }
                            }
                        }

                        // 远端正文 / 已删除提示
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.minimumWidth: Kirigami.Units.gridUnit * 12
                            spacing: Kirigami.Units.smallSpacing

                            Controls.Label {
                                text: qsTr("远端")
                                color: Kirigami.Theme.disabledTextColor
                                font.bold: true
                            }

                            // RemoteDeleted：显示"远端已删除此文件"，不伪造空字符串。
                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                visible: root.remoteDeleted

                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    color: Kirigami.Theme.backgroundColor
                                    border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
                                    border.width: 1
                                    radius: Kirigami.Units.smallSpacing

                                    Controls.Label {
                                        anchors.centerIn: parent
                                        width: parent.width - Kirigami.Units.largeSpacing
                                        text: qsTr("远端已删除此文件")
                                        color: Kirigami.Theme.disabledTextColor
                                        wrapMode: Text.Wrap
                                        horizontalAlignment: Text.AlignHCenter
                                    }
                                }
                            }

                            Controls.Label {
                                objectName: "missingRemoteConflictPreview"
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                visible: !root.remoteDeleted && !root.remoteTextAvailable
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                wrapMode: Text.Wrap
                                text: qsTr("没有可用的远端正文预览。")
                            }

                            // 空字符串是有效的空正文；旧冲突没有预览时不伪造空文。
                            Controls.ScrollView {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                visible: !root.remoteDeleted
                                clip: true
                                // Issue #782 评论 5855709706: 桌面鼠标左键不能按住空白处拖页面。
                                Component.onCompleted: {
                                    if (contentItem) contentItem.acceptedButtons = Qt.NoButton
                                }

                                Controls.TextArea {
                                    selectionColor: "transparent"
                                    selectedTextColor: color
                                    readOnly: true
                                    text: root.preview ? (root.preview.remoteContent || "") : ""
                                    color: Kirigami.Theme.textColor
                                    wrapMode: TextEdit.Wrap
                                    background: Rectangle {
                                        color: Kirigami.Theme.backgroundColor
                                        border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
                                        border.width: 1
                                        radius: Kirigami.Units.smallSpacing
                                    }
                                    RoundedTextSelection {
                                        target: parent
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        Controls.Label {
            objectName: "conflictResolutionFailure"
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            visible: root.resolutionError.length > 0
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: root.resolutionError
            color: Kirigami.Theme.negativeTextColor
        }

        // ── Footer：三个动作按钮 ──
        // Footer 只保留一份动作模型：空间紧凑时用 Controls.Menu，正常时横排显示。
        // 预览区域使用余下高度；本地和远端正文分别在自己的 ScrollView 内滚动。
        // Issue #900：按钮迁移到 KDE Controls.Button / Controls.MenuItem，
        // 间距走 Kirigami.Units.smallSpacing，primary 按钮用 highlighted。
        Rectangle {
            id: footerRect
            Layout.fillWidth: true
            Layout.preferredHeight: root._isCompactFooter ? root._oneRowFooterHeight : root._horizontalFooterHeight
            color: "transparent"

            // 三个动作模型：primary 按钮用 highlighted，其余普通。
            // 紧凑布局的 Menu 也复用这一份，不另写三套业务。
            readonly property var _actionModel: [
                { text: qsTr("保留本地"), action: "keep_local", primary: false },
                { text: qsTr("采用远端"), action: "take_remote", primary: false },
                { text: qsTr("手动合并后标记已解决"), action: "mark_merged", primary: true }
            ]

            // 紧凑空间：单个"操作"按钮 + Menu（复用同一份 _actionModel）。
            Item {
                anchors.fill: parent
                visible: root._isCompactFooter

                Controls.Button {
                    anchors.fill: parent
                    anchors.margins: Kirigami.Units.smallSpacing
                    text: qsTr("操作")
                    enabled: root.conflicts.length > 0
                    onClicked: actionMenu.popup()
                }

                Controls.Menu {
                    id: actionMenu
                    Repeater {
                        model: footerRect._actionModel
                        delegate: Controls.MenuItem {
                            text: modelData.text
                            onTriggered: root.resolveAction(modelData.action)
                        }
                    }
                }
            }

            // 桌面操作行：横排三个动作。
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Kirigami.Units.smallSpacing
                anchors.rightMargin: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing
                visible: !root._isCompactFooter

                Repeater {
                    model: footerRect._actionModel
                    delegate: Controls.Button {
                        Layout.fillWidth: true
                        text: modelData.text
                        highlighted: modelData.primary
                        enabled: root.conflicts.length > 0
                        onClicked: root.resolveAction(modelData.action)
                    }
                }
            }

        }
    }
}
