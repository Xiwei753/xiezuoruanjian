// =============================================================================
// GlobalSearchOverlay.qml — Linux Qt 全局搜索浮层
// =============================================================================
//
// 搜索数据、排序、分页游标与原文定位全部来自 Core；本文件只负责输入、
// 结果展示和把用户点击交回 main.qml 导航。打开时自动聚焦，Esc 关闭，
// 只有点击结果才跳转。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami

Item {
    id: root
    anchors.fill: parent
    visible: false
    focus: visible
    z: 1000

    property var searchBackendRef: null
    // 设计 token 由调用方注入；搜索浮层是可独立加载的全屏 Item，未接线时
    // 用 32% 黑兜底，保证遮罩仍可渲染且不读 null 的属性。
    property var dt: null
    property var context: ({})
    property string selectedScope: "all"
    readonly property var searchScopes: [
        { key: "all", label: qsTr("全部") },
        { key: "starmaps", label: qsTr("星图") },
        { key: "starmapNode", label: qsTr("节点") },
        { key: "titles", label: qsTr("标题") },
        { key: "setting", label: qsTr("设置") },
        { key: "chapterBody", label: qsTr("正文") }
    ]
    property var results: []
    property string nextCursor: ""
    property string pendingRequestId: ""
    property string message: ""
    property bool loading: false
    property bool loadingMore: false
    property bool searched: false
    property Item previousFocusItem: null

    signal resultActivated(var result)
    signal closed()

    function open(ctx) {
        if (!visible && Window.window)
            previousFocusItem = Window.window.activeFocusItem
        context = ctx || ({})
        selectedScope = "all"
        message = ""
        results = []
        nextCursor = ""
        pendingRequestId = ""
        searched = false
        loading = false
        loadingMore = false
        debounceTimer.stop()
        queryField.text = ""
        visible = true
        Qt.callLater(function() {
            if (root.visible)
                queryField.forceActiveFocus()
        })
    }

    function close(restoreFocus) {
        const previous = previousFocusItem
        previousFocusItem = null
        debounceTimer.stop()
        pendingRequestId = ""
        loading = false
        loadingMore = false
        visible = false
        // 取消回到发起搜索的控件，结果跳转由目标页面决定焦点。
        if (restoreFocus && previous && previous.visible && previous.enabled)
            previous.forceActiveFocus()
        closed()
    }

    function showMessage(text) {
        message = text || ""
    }

    function clearResults() {
        results = []
        nextCursor = ""
        searched = false
        loading = false
        loadingMore = false
        pendingRequestId = ""
    }

    function selectScope(scope) {
        if (selectedScope === scope) return
        selectedScope = scope
        debounceTimer.stop()
        message = ""
        clearResults()
        if (queryField.text.trim().length > 0)
            executeSearch(false)
    }

    function executeSearch(append) {
        if (!searchBackendRef) return
        var keyword = queryField.text.trim()
        if (keyword.length === 0) {
            clearResults()
            return
        }
        if (append && (!nextCursor || loading || loadingMore)) return

        loading = !append
        loadingMore = append
        message = ""
        pendingRequestId = searchBackendRef.search(
            keyword,
            selectedScope,
            40,
            append ? nextCursor : "",
            JSON.stringify(context || ({})),
            append
        )
    }

    function finishSearch(requestId, pageJson, append, errorText) {
        if (String(requestId) !== String(pendingRequestId)) return
        pendingRequestId = ""
        loading = false
        loadingMore = false
        if (errorText && String(errorText).length > 0) {
            message = qsTr("搜索失败：%1").arg(String(errorText))
            return
        }
        var page = null
        try {
            page = JSON.parse(String(pageJson || "{}"))
        } catch (e) {
            message = qsTr("搜索结果格式异常")
            return
        }
        var items = page && page.items ? page.items : []
        results = append ? results.concat(items) : items
        nextCursor = page && page.nextCursor ? String(page.nextCursor) : ""
        searched = true
    }

    function utf16IndexForByte(text, targetByte) {
        var bytes = 0
        var index = 0
        while (index < text.length && bytes < targetByte) {
            var codePoint = text.codePointAt(index)
            var width = codePoint <= 0x7f ? 1
                : codePoint <= 0x7ff ? 2
                : codePoint <= 0xffff ? 3 : 4
            if (bytes + width > targetByte) break
            bytes += width
            index += codePoint > 0xffff ? 2 : 1
        }
        return index
    }

    function escapeHtml(text) {
        return String(text)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;")
    }

    function summaryHtml(item) {
        var text = item && item.summary ? String(item.summary) : ""
        var ranges = item && item.summaryMatchRanges ? item.summaryMatchRanges : []
        if (!ranges || ranges.length === 0) return escapeHtml(text)

        var marks = []
        for (var i = 0; i < ranges.length; i += 1) {
            var range = ranges[i]
            if (!range || range.length < 2) continue
            var start = utf16IndexForByte(text, Number(range[0]))
            var end = utf16IndexForByte(text, Number(range[1]))
            if (end > start) marks.push({ start: start, end: end })
        }
        marks.sort(function(a, b) { return a.start - b.start || a.end - b.end })
        if (marks.length === 0) return escapeHtml(text)

        var highlight = String(Kirigami.Theme.highlightColor)
        var html = ""
        var cursor = 0
        for (var markIndex = 0; markIndex < marks.length; markIndex += 1) {
            var mark = marks[markIndex]
            if (mark.start < cursor || mark.end <= mark.start) continue
            html += escapeHtml(text.slice(cursor, mark.start))
            html += "<b><font color=\"" + highlight + "\">"
            html += escapeHtml(text.slice(mark.start, mark.end))
            html += "</font></b>"
            cursor = mark.end
        }
        html += escapeHtml(text.slice(cursor))
        return html
    }

    function resultTypeLabel(item) {
        if (!item) return ""
        switch (item.scope) {
        case "setting": return qsTr("设置")
        case "chapterBody": return qsTr("正文")
        case "chapterTitle": return qsTr("章节标题")
        case "chapterNote": return qsTr("章节备注")
        case "projectTitle": return qsTr("作品")
        case "volumeTitle": return qsTr("卷")
        case "starmapTitle": return qsTr("星图")
        case "starmapNode": return qsTr("星图 · 节点")
        case "starmapEdgeLabel": return qsTr("星图 · 连线")
        case "starmapLink": return qsTr("星图 · 链接")
        case "starmapEmbed": return qsTr("星图 · 嵌入")
        case "annotationTag": return qsTr("标签")
        case "annotationEntry": return qsTr("专有名词")
        case "annotationLink": return qsTr("词条链接")
        default: return ""
        }
    }

    Keys.onEscapePressed: function(event) {
        root.close(true)
        event.accepted = true
    }

    Rectangle {
        anchors.fill: parent
        // 遮罩统一取 DesignTokens.scrimOverlay（32% 黑）；此前单独写 0.38，
        // 与星图/同步弹窗的 0.32 不一致。
        color: root.dt ? root.dt.scrimOverlay : Qt.rgba(0, 0, 0, 0.32)
        MouseArea {
            anchors.fill: parent
            onClicked: root.close(true)
        }
    }

    Rectangle {
        id: panel
        anchors.centerIn: parent
        width: Math.min(760, root.width, Math.max(360, root.width - Kirigami.Units.gridUnit * 4))
        height: Math.min(620, Math.max(320, root.height - Kirigami.Units.gridUnit * 5))
        radius: Kirigami.Units.largeSpacing
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
        clip: true

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Icon {
                    source: "edit-find"
                    implicitWidth: Kirigami.Units.iconSizes.medium
                    implicitHeight: implicitWidth
                    color: Kirigami.Theme.textColor
                }

                TextField {
                    selectionColor: "transparent"
                    selectedTextColor: color
                    id: queryField
                    Layout.fillWidth: true
                    placeholderText: qsTr("搜索作品、卷、章节、星图与设置…")
                    selectByMouse: true
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize + 1
                    onTextChanged: {
                        root.message = ""
                        // 关键词改变后，上次的行、游标和在途回执都不再属于当前查询。
                        root.clearResults()
                        debounceTimer.stop()
                        if (text.trim().length > 0)
                            debounceTimer.start()
                    }
                    onAccepted: {
                        debounceTimer.stop()
                        root.executeSearch(false)
                    }
                    Keys.onEscapePressed: function(event) {
                        root.close(true)
                        event.accepted = true
                    }
                    RoundedTextSelection {
                        target: parent
                    }
                }

                BusyIndicator {
                    running: root.loading || root.loadingMore
                    visible: running
                    implicitWidth: Kirigami.Units.iconSizes.medium
                    implicitHeight: implicitWidth
                }

                ToolButton {
                    icon.name: "window-close"
                    text: qsTr("关闭")
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("关闭搜索（Esc）")
                    onClicked: root.close(true)
                }
            }

            ButtonGroup {
                id: scopeGroup
            }

            Flow {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    model: root.searchScopes

                    Button {
                        required property var modelData
                        objectName: "searchScope-" + modelData.key
                        text: modelData.label
                        checkable: true
                        checked: root.selectedScope === modelData.key
                        ButtonGroup.group: scopeGroup
                        // Mouse changes the filter without interrupting typing.
                        // Tab and Space still select filters using the keyboard.
                        focusPolicy: Qt.TabFocus
                        onClicked: root.selectScope(modelData.key)
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Kirigami.Theme.disabledTextColor
                opacity: 0.35
            }

            Label {
                Layout.fillWidth: true
                visible: root.message.length > 0
                text: root.message
                color: Kirigami.Theme.negativeTextColor
                wrapMode: Text.WordWrap
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 120

                ListView {
                    id: resultList
                    anchors.fill: parent
                    visible: root.results.length > 0
                    clip: true
                    spacing: Kirigami.Units.smallSpacing
                    model: root.results

                    ScrollBar.vertical: ScrollBar {}

                    delegate: Rectangle {
                        id: resultRow
                        required property var modelData
                        width: resultList.width
                        height: resultContent.implicitHeight + Kirigami.Units.largeSpacing * 2
                        radius: Kirigami.Units.smallSpacing
                        color: Kirigami.Theme.alternateBackgroundColor

                        Rectangle {
                            anchors.fill: parent
                            radius: parent.radius
                            color: Kirigami.Theme.highlightColor
                            opacity: rowMouse.containsMouse ? 0.14 : 0
                        }

                        MouseArea {
                            id: rowMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: root.resultActivated(resultRow.modelData)
                        }

                        ColumnLayout {
                            id: resultContent
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.margins: Kirigami.Units.largeSpacing
                            spacing: Kirigami.Units.smallSpacing

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                Label {
                                    Layout.fillWidth: true
                                    text: resultRow.modelData.title || qsTr("未命名")
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    color: Kirigami.Theme.textColor
                                }

                                Rectangle {
                                    visible: root.resultTypeLabel(resultRow.modelData).length > 0
                                    implicitWidth: fieldText.implicitWidth + Kirigami.Units.smallSpacing * 2
                                    implicitHeight: fieldText.implicitHeight + 2
                                    radius: height / 2
                                    readonly property color tint: Kirigami.Theme.highlightColor
                                    color: Qt.rgba(tint.r, tint.g, tint.b, 0.22)

                                    Label {
                                        id: fieldText
                                        anchors.centerIn: parent
                                        text: root.resultTypeLabel(resultRow.modelData)
                                        font.pointSize: Kirigami.Theme.defaultFont.pointSize - 1
                                        color: Kirigami.Theme.textColor
                                    }
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                text: resultRow.modelData.path || ""
                                font.pointSize: Kirigami.Theme.defaultFont.pointSize - 1
                                color: Kirigami.Theme.disabledTextColor
                                elide: Text.ElideMiddle
                            }

                            Label {
                                Layout.fillWidth: true
                                textFormat: Text.StyledText
                                text: root.summaryHtml(resultRow.modelData)
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                                elide: Text.ElideRight
                                color: Kirigami.Theme.textColor
                            }
                        }
                    }
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    width: parent.width * 0.8
                    spacing: Kirigami.Units.smallSpacing
                    visible: root.results.length === 0 && !root.loading

                    Kirigami.Icon {
                        Layout.alignment: Qt.AlignHCenter
                        source: "edit-find"
                        implicitWidth: Kirigami.Units.iconSizes.huge
                        implicitHeight: implicitWidth
                        opacity: 0.35
                        color: Kirigami.Theme.textColor
                    }

                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        text: root.searched
                            ? qsTr("没有找到匹配内容")
                            : qsTr("输入关键词开始搜索")
                        color: Kirigami.Theme.disabledTextColor
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true

                Label {
                    Layout.fillWidth: true
                    text: root.results.length > 0
                        ? qsTr("已显示 %1 条结果").arg(root.results.length)
                        : ""
                    color: Kirigami.Theme.disabledTextColor
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize - 1
                }

                Button {
                    visible: root.nextCursor.length > 0
                    enabled: !root.loading && !root.loadingMore
                    text: root.loadingMore ? qsTr("正在加载…") : qsTr("加载更多")
                    onClicked: root.executeSearch(true)
                }
            }
        }
    }

    Connections {
        target: root.searchBackendRef
        function onResults_ready(request_id, page_json, append, error) {
            root.finishSearch(request_id, page_json, append, error)
        }
    }

    Timer {
        id: debounceTimer
        interval: 220
        repeat: false
        onTriggered: root.executeSearch(false)
    }
}
