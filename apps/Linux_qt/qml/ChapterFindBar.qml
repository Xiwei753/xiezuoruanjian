import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Pane {
    id: root
    objectName: "chapterFindBar"

    required property var editor
    required property string chapterIdentity
    required property bool ready
    signal revealRequested()
    signal closed()

    visible: false
    padding: Kirigami.Units.smallSpacing
    property bool replacing: false
    property var matches: []
    property int currentMatch: -1
    property var matchRevision
    property string resultMessage: ""

    function openFind(showReplacement) {
        replacing = showReplacement
        visible = true
        queryField.forceActiveFocus()
        queryField.selectAll()
        refresh(editor.selection_start_byte, true)
    }

    function closeFind(restoreFocus) {
        if (!visible)
            return
        visible = false
        refreshTimer.stop()
        matches = []
        currentMatch = -1
        resultMessage = ""
        if (restoreFocus)
            closed()
    }

    onChapterIdentityChanged: closeFind(false)
    onReadyChanged: if (!ready) closeFind(false)
    Keys.onEscapePressed: function(event) {
        if (queryField.inputMethodComposing || replacementField.inputMethodComposing)
            event.accepted = false
        else
            closeFind(true)
    }


    function refresh(startByte, reveal) {
        refreshTimer.stop()
        if (!visible || !ready)
            return
        matchRevision = editor.text_revision
        matches = JSON.parse(editor.chapter_matches(queryField.text))
        currentMatch = matches.findIndex(function(range) { return range[0] >= startByte })
        if (currentMatch < 0 && matches.length > 0)
            currentMatch = 0
        if (reveal)
            revealMatch()
    }

    function revealMatch() {
        if (currentMatch < 0)
            return
        let range = matches[currentMatch]
        if (editor.reveal_text_match(range[0], range[1], queryField.text, matchRevision))
            revealRequested()
    }

    function step(delta) {
        resultMessage = ""
        if (refreshTimer.running || matchRevision !== editor.text_revision) {
            refresh(editor.selection_start_byte, true)
            return
        }
        if (matches.length === 0)
            return
        currentMatch = (currentMatch + delta + matches.length) % matches.length
        revealMatch()
    }

    function replaceOne() {
        if (!ready || currentMatch < 0 || refreshTimer.running || matchRevision !== editor.text_revision)
            return
        let range = matches[currentMatch]
        if (editor.replace_text_match(range[0], range[1], queryField.text, replacementField.text, matchRevision)) {
            refresh(editor.selection_end_byte, true)
            resultMessage = qsTr("已替换 1 处")
        }
    }

    function replaceAll() {
        if (!ready || matches.length === 0 || refreshTimer.running || matchRevision !== editor.text_revision)
            return
        let count = matches.length
        if (editor.replace_all_text_matches(queryField.text, replacementField.text, matchRevision)) {
            refresh(editor.selection_start_byte, false)
            resultMessage = qsTr("已替换 %1 处").arg(count)
        }
    }

    Timer {
        id: refreshTimer
        interval: 120
        onTriggered: root.refresh(root.editor.selection_start_byte, false)
    }

    Connections {
        target: root.editor
        function onText_changed() {
            if (root.visible) {
                root.resultMessage = ""
                refreshTimer.restart()
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent

        RowLayout {
            Layout.fillWidth: true

            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: queryField
                objectName: "chapterFindQuery"
                Layout.fillWidth: true
                placeholderText: qsTr("查找本章正文")
                onTextChanged: {
                    root.resultMessage = ""
                    root.refresh(root.editor.selection_start_byte, true)
                }
                Keys.onReturnPressed: function(event) {
                    if (!inputMethodComposing)
                        root.step((event.modifiers & Qt.ShiftModifier) ? -1 : 1)
                    else
                        event.accepted = false
                }
                RoundedTextSelection {
                    target: parent
                }
            }

            Label {
                text: root.matches.length > 0
                    ? qsTr("%1 / %2").arg(root.currentMatch + 1).arg(root.matches.length)
                    : (queryField.text.length ? qsTr("未找到") : "")
            }
            ToolButton {
                text: qsTr("上一处")
                icon.name: "go-up"
                display: AbstractButton.IconOnly
                Accessible.name: text
                enabled: root.matches.length > 0
                onClicked: root.step(-1)
            }
            ToolButton {
                text: qsTr("下一处")
                icon.name: "go-down"
                display: AbstractButton.IconOnly
                Accessible.name: text
                enabled: root.matches.length > 0
                onClicked: root.step(1)
            }
            ToolButton {
                text: qsTr("关闭查找")
                icon.name: "window-close"
                display: AbstractButton.IconOnly
                Accessible.name: text
                onClicked: root.closeFind(true)
            }
        }

        RowLayout {
            visible: root.replacing
            Layout.fillWidth: true
            readonly property bool canReplace: root.ready && !refreshTimer.running
                && root.matches.length > 0 && replacementField.text !== queryField.text

            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: replacementField
                objectName: "chapterFindReplacement"
                Layout.fillWidth: true
                placeholderText: qsTr("替换为")
                RoundedTextSelection {
                    target: parent
                }
            }
            Button {
                objectName: "chapterReplaceNext"
                text: qsTr("替换")
                enabled: parent.canReplace
                onClicked: root.replaceOne()
            }
            Button {
                objectName: "chapterReplaceAll"
                text: qsTr("全部替换")
                enabled: parent.canReplace
                onClicked: root.replaceAll()
            }
        }

        Label {
            visible: root.resultMessage !== ""
            text: root.resultMessage
        }
    }
}
