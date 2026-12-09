import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

ColumnLayout {
    id: root
    required property var backend
    property var selection: null
    property var shownFrame: null
    property string shownId: ""
    property string feedback: ""
    property bool busy: false
    property double startedAt: 0
    property real durationMs: 0

    function refresh() {
        playback.stop()
        const data = backend ? backend.handdrawn_state_json() : ""
        selection = data ? JSON.parse(data) : null
        const resources = selection ? selection.resources : []
        const ids = resources.map(resource => resource.id)
        if (ids.indexOf(shownId) < 0)
            shownId = ids.length ? ids[0] : ""
        resourcePicker.currentIndex = ids.indexOf(shownId)
        showFrame(-1)
    }

    function showFrame(time) {
        const text = backend && shownId ? backend.handdrawn_frame_json(shownId, time, true) : ""
        if (text || time < 0)
            shownFrame = text ? JSON.parse(text) : null
    }

    function changeTheme(operation, source, enabled) {
        if (!backend || busy)
            return
        busy = true
        feedback = ""
        playback.stop()
        backend.update_handdrawn(operation, source, enabled)
    }

    Component.onCompleted: refresh()
    onBackendChanged: Qt.callLater(refresh)

    Connections {
        target: root.backend
        function onHanddrawn_updated(error) {
            root.busy = false
            root.feedback = error ? qsTr("无法更新手绘资源，已保留当前选择。") : ""
            root.refresh()
        }
    }

    FileDialog {
        id: bundlePicker
        title: qsTr("导入手绘资源")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("手绘资源包 (*.sjart)")]
        onAccepted: root.changeTheme("import", selectedFile, true)
    }

    Timer {
        id: playback
        interval: 33
        repeat: true
        onTriggered: {
            const elapsed = Date.now() - root.startedAt
            if (elapsed >= root.durationMs) {
                stop()
                root.showFrame(-1)
            } else {
                root.showFrame(elapsed)
            }
        }
    }

    FormCard.FormButtonDelegate {
        Layout.fillWidth: true
        enabled: root.backend !== null && !root.busy
        text: root.selection && root.selection.name ? qsTr("替换手绘资源") : qsTr("导入手绘资源")
        description: root.selection && root.selection.name ? root.selection.name : qsTr("选择手作导出的资源包")
        descriptionItem.textFormat: Text.PlainText
        onClicked: bundlePicker.open()
    }
    FormCard.FormSwitchDelegate {
        Layout.fillWidth: true
        visible: !!root.selection && !!root.selection.name
        enabled: !root.busy
        text: qsTr("使用手绘资源")
        checked: root.selection ? root.selection.enabled : false
        onToggled: root.changeTheme("enable", "", checked)
    }
    FormCard.FormSwitchDelegate {
        Layout.fillWidth: true
        visible: !!root.selection && !!root.selection.name
        enabled: !root.busy && !!root.selection && root.selection.enabled
        text: qsTr("手绘图标动画")
        description: qsTr("图标出现时按原笔顺播放一次")
        checked: !!root.selection && root.selection.animationsEnabled === true
        onToggled: root.changeTheme("animate", "", checked)
    }
    FormCard.FormButtonDelegate {
        Layout.fillWidth: true
        visible: !!root.selection && !!root.selection.name
        enabled: !root.busy
        text: qsTr("恢复默认图标")
        onClicked: root.changeTheme("reset", "", false)
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !!root.selection && !!root.selection.name
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        ComboBox {
            id: resourcePicker
            Layout.fillWidth: true
            textRole: "id"
            Accessible.name: qsTr("预览资源")
            model: root.selection ? root.selection.resources : []
            onActivated: function(index) {
                playback.stop()
                root.shownId = model[index].id
                root.showFrame(-1)
            }
        }
        HanddrawnCanvas {
            Layout.preferredWidth: 64
            Layout.preferredHeight: 64
            frame: root.shownFrame
            foreground: Kirigami.Theme.textColor
            accent: Kirigami.Theme.highlightColor
        }
    }
    RowLayout {
        visible: !!root.selection && !!root.selection.name
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Button {
            text: qsTr("播放笔迹")
            enabled: !!root.shownFrame && root.shownFrame.durationMs > 0 && !root.busy
            onClicked: {
                root.durationMs = root.shownFrame.durationMs
                root.startedAt = Date.now()
                root.showFrame(0)
                playback.restart()
            }
        }
        Button {
            text: qsTr("停止播放")
            enabled: playback.running
            onClicked: {
                playback.stop()
                root.showFrame(-1)
            }
        }
    }
    Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        visible: root.feedback !== ""
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        text: root.feedback
    }
}
