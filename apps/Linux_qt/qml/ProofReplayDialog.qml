// =============================================================================
// ProofReplayDialog.qml — 手写证明回放（Issue #1008）
// =============================================================================
// 只渲染 Core 返回的正文、选区、来源和进度；不自行推演编辑规则。
// 时间轴按章节内事件位置（0..N）定位，全局 seq 仅用于链校验展示。
// 播放间隔由相邻事件真实时间差和倍速计算。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Dialog {
    id: root

    property var editorBackendRef: null
    property var settingsBackendRef: null
    property var syncBackendRef: null
    property var deviceAliases: ({})
    property string chapterId: ""
    property string deviceId: ""
    property string selectedDeviceId: ""
    property var dt: null
    property var frame: null
    property bool hasNoProofRecords: false
    property int currentPosition: 0
    property int totalEvents: 0
    property real currentTimestamp: 0
    property real nextTimestamp: 0
    property bool playing: false
    property real playbackSpeed: 1.0
    property int playbackInterval: 260
    property string exportJson: ""

    title: qsTr("手写证明回放")
    modal: true
    width: 760
    height: 620
    anchors.centerIn: parent

    function updatePlaybackInterval() {
        var delta = nextTimestamp > currentTimestamp
                ? nextTimestamp - currentTimestamp : 260
        playbackInterval = Math.max(40, Math.min(2000,
                Math.round(delta / Math.max(0.5, playbackSpeed))))
    }

    function deviceKind(branch) {
        let platform = ""
        switch (branch.platform) {
        case "desktop": platform = "Linux"; break
        case "windows": platform = "Windows"; break
        case "harmony": platform = qsTr("鸿蒙"); break
        case "android": platform = "Android"; break
        case "apple": platform = qsTr("苹果"); break
        }

        let kind = ""
        switch (branch.deviceClass) {
        case "phone": kind = qsTr("手机"); break
        case "tablet": kind = qsTr("平板"); break
        case "desktop": kind = qsTr("电脑"); break
        }
        if (!kind)
            return platform || qsTr("设备")
        if (!platform)
            return kind
        return branch.platform === "harmony" || branch.platform === "apple"
                ? qsTr("%1%2").arg(platform).arg(kind)
                : qsTr("%1 %2").arg(platform).arg(kind)
    }

    function deviceAlias(id) {
        return Object.prototype.hasOwnProperty.call(deviceAliases, id) ? deviceAliases[id] : ""
    }

    function branchOptions() {
        if (!frame)
            return []
        const branches = (frame.branches || []).slice()
        // 只有检查点的分支仍可命名，但不要把它冒充为事件分支选项。
        const displayed = branches.some(branch => branch.deviceId === frame.deviceId)
                ? branches : branches.concat({deviceId: frame.deviceId})
        const names = displayed.map(branch => deviceAlias(branch.deviceId) || deviceKind(branch))
        return displayed.map((branch, index) => {
            const name = names[index]
            const duplicate = names.some((other, j) => j !== index && other === name)
            let label = name
            if (duplicate || name === qsTr("设备")) {
                // 仅在需要时展示短后缀；同类设备后缀偶然相同时延长到能区分。
                let length = 6
                while (length < branch.deviceId.length && displayed.some((candidate, j) =>
                            j !== index && names[j] === name
                            && candidate.deviceId.slice(-length) === branch.deviceId.slice(-length)))
                    length++
                label = qsTr("%1 · %2").arg(name).arg(branch.deviceId.slice(-length))
            }
            return {deviceId: branch.deviceId, label: label}
        })
    }

    function editSource(source) {
        switch (source) {
        case "human_typed": return qsTr("键盘输入")
        case "pasted": return qsTr("粘贴")
        case "deleted": return qsTr("删除")
        case "ai_inserted": return qsTr("AI 插入")
        case "sync_remote": return qsTr("远程同步")
        default: return qsTr("未知")
        }
    }

    function currentFrameMetadata() {
        if (!frame)
            return ""
        const stamp = currentTimestamp > 0
                ? Qt.formatDateTime(new Date(currentTimestamp), "yyyy-MM-dd HH:mm:ss.zzz tt") : ""
        if (frame.eventId) {
            const source = editSource(frame.source)
            return stamp ? qsTr("来源：%1 · 发生时间 %2").arg(source).arg(stamp)
                         : qsTr("来源：%1 · 事件时间未知").arg(source)
        }
        if (stamp)
            return qsTr("正文检查点 · 记录时间 %1").arg(stamp)
        return qsTr("起始正文")
    }

    function loadFrame(position, requestedDeviceId) {
        if (!editorBackendRef || !editorBackendRef.replay_chapter_proof_object || !chapterId)
            return false
        var request = {
            "chapterId": chapterId,
            "deviceId": requestedDeviceId === undefined ? selectedDeviceId : requestedDeviceId
        }
        if (position !== null && position !== undefined && position >= 0)
            request.targetIndex = position
        var next = null
        try {
            next = JSON.parse(editorBackendRef.replay_chapter_proof_object(JSON.stringify(request)))
        } catch (error) {
            // 后端未返回一帧，统一暂停并保留上一帧。
        }
        if (next && next.noProofRecords === true && !request.deviceId && !frame) {
            hasNoProofRecords = true
            playing = false
            errorLabel.text = ""
            return true
        }
        hasNoProofRecords = false
        if (!next || next.valid === undefined || typeof next.position !== "number") {
            playing = false
            errorLabel.text = qsTr("无法读取回放数据")
            return false
        }
        // 后续定位与导出沿用实际成功读取的设备，而不是尚未成功的选择。
        selectedDeviceId = String(next.deviceId || request.deviceId)
        deviceAliases = next.deviceAliases || ({})
        frame = next
        totalEvents = Number(next.totalEvents || 0)
        currentPosition = Number(next.position || 0)
        currentTimestamp = Number(next.timestampMs || 0)
        nextTimestamp = Number(next.nextTimestampMs || 0)
        updatePlaybackInterval()
        errorLabel.text = (next.errors && next.errors.length > 0)
                ? next.errors.join("\n") : ""
        return true
    }

    function refreshDeviceAliases() {
        const json = settingsBackendRef ? settingsBackendRef.proof_device_aliases_json() : ""
        if (json)
            deviceAliases = JSON.parse(json)
    }

    function openForChapter(chapter, device) {
        chapterId = String(chapter || "")
        deviceId = String(device || "")
        selectedDeviceId = deviceId
        deviceAliases = ({})
        playing = false
        exportJson = ""
        frame = null
        hasNoProofRecords = false
        totalEvents = 0
        currentPosition = 0
        loadFrame(null)
        open()
    }

    function step(delta) {
        var next = Math.max(0, Math.min(totalEvents, currentPosition + delta))
        if (next !== currentPosition)
            loadFrame(next)
    }

    function togglePlayback() {
        if (playing) {
            playing = false
            return
        }
        if (totalEvents === 0)
            return
        // 弹窗打开显示最新正文；在末尾按播放才回到第一笔之前。
        if (currentPosition >= totalEvents && !loadFrame(0))
            return
        playing = true
    }

    onClosed: playing = false

    Connections {
        target: root.syncBackendRef
        enabled: root.visible
        function onSync_action_completed() { root.refreshDeviceAliases() }
    }

    Timer {
        interval: root.playbackInterval
        repeat: true
        running: root.playing
        onTriggered: {
            root.step(1)
            if (root.currentPosition >= root.totalEvents)
                root.playing = false
        }
    }

    header: Label {
        text: root.title
        font.pixelSize: 18
        padding: 12
    }

    contentItem: ColumnLayout {
        spacing: 10

        RowLayout {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            spacing: 8

            Button {
                text: root.playing ? qsTr("暂停") : qsTr("播放")
                enabled: root.totalEvents > 0
                onClicked: root.togglePlayback()
            }
            Button {
                text: qsTr("上一步")
                enabled: root.currentPosition > 0
                onClicked: { root.playing = false; root.step(-1) }
            }
            Button {
                text: qsTr("下一步")
                enabled: root.currentPosition < root.totalEvents
                onClicked: { root.playing = false; root.step(1) }
            }
            Label {
                Layout.fillWidth: true
                text: root.frame
                      ? qsTr("事件 %1 / %2")
                            .arg(root.currentPosition).arg(root.totalEvents)
                      : qsTr("无事件")
                elide: Text.ElideRight
            }
            ComboBox {
                Layout.preferredWidth: 90
                model: [0.5, 1.0, 2.0, 4.0]
                currentIndex: 1
                textRole: "modelData"
                onActivated: {
                    root.playbackSpeed = Number(model[currentIndex])
                    root.updatePlaybackInterval()
                }
            }
        }

        Slider {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            from: 0
            to: Math.max(1, root.totalEvents)
            stepSize: 1
            value: root.currentPosition
            enabled: root.totalEvents > 0
            onMoved: {
                root.playing = false
                root.loadFrame(Math.round(value))
            }
        }

        RowLayout {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            Label { text: qsTr("设备分支"); font.pixelSize: 12 }
            ComboBox {
                id: deviceBox
                Layout.fillWidth: true
                readonly property var branchLabels: root.branchOptions()
                textRole: "label"
                contentItem: Label {
                    text: deviceBox.displayText
                    textFormat: Text.PlainText
                    font: deviceBox.font
                    elide: Text.ElideRight
                    verticalAlignment: Text.AlignVCenter
                }
                delegate: ItemDelegate {
                    id: branchDelegate
                    required property int index
                    required property string label
                    width: ListView.view.width
                    highlighted: deviceBox.highlightedIndex === index
                    contentItem: Label {
                        text: branchDelegate.label
                        textFormat: Text.PlainText
                        font: deviceBox.font
                        elide: Text.ElideRight
                        verticalAlignment: Text.AlignVCenter
                    }
                }
                model: root.frame ? branchLabels.slice(0, (root.frame.branches || []).length) : []
                // Core 可选中仅有检查点的设备，不一定在事件分支列表。
                currentIndex: indexForSelectedDevice()
                displayText: {
                    const row = branchLabels.find(branch => branch.deviceId === root.selectedDeviceId)
                    return row ? row.label : ""
                }
                function indexForSelectedDevice() {
                    return model.findIndex(branch => branch.deviceId === root.selectedDeviceId)
                }
                onActivated: {
                    root.playing = false
                    root.loadFrame(null, model[currentIndex].deviceId)
                    currentIndex = Qt.binding(indexForSelectedDevice)
                }
            }
            Button {
                text: qsTr("设备名称")
                visible: !!root.settingsBackendRef
                enabled: !!root.frame && root.selectedDeviceId.length > 0
                onClicked: {
                    root.playing = false
                    aliasInput.text = root.deviceAlias(root.selectedDeviceId)
                    aliasDialog.open()
                }
            }
        }

        RowLayout {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            Label {
                Layout.fillWidth: true
                text: root.currentFrameMetadata()
                wrapMode: Text.Wrap
                font.pixelSize: 12
            }
            Label {
                text: qsTr("链序号 %1").arg(root.frame ? Number(root.frame.seq || 0) : 0)
                font.pixelSize: 12
                opacity: 0.7
            }
        }

        Label {
            visible: root.hasNoProofRecords
            Layout.fillWidth: true
            Layout.fillHeight: true
            text: qsTr("暂无已保存的回放记录")
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }

        ScrollView {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            Layout.fillHeight: true
            TextArea {
                id: proofText
                readOnly: true
                wrapMode: TextArea.Wrap
                text: root.frame ? String(root.frame.text || "") : ""
                placeholderText: qsTr("该章节还没有可回放的编辑事件")
                font.pixelSize: 15
            }
        }

        Label {
            id: errorLabel
            Layout.fillWidth: true
            color: "#c0392b"
            wrapMode: Text.Wrap
            visible: text.length > 0
        }

        RowLayout {
            Layout.fillWidth: true
            Label {
                visible: !root.hasNoProofRecords
                Layout.fillWidth: true
                text: root.frame && root.frame.valid
                      ? qsTr("哈希链校验通过")
                      : qsTr("校验未通过或记录不完整")
                color: root.frame && root.frame.valid ? "#2d7d46" : "#b9770e"
            }
            Button {
                text: qsTr("导出证明包")
                visible: !root.hasNoProofRecords
                enabled: !root.hasNoProofRecords && !!root.editorBackendRef && root.chapterId.length > 0
                onClicked: {
                    var exported = JSON.parse(root.editorBackendRef.export_chapter_proof_object(
                                root.chapterId, root.selectedDeviceId))
                    if (!exported || exported.containsHistoricalText === undefined) {
                        errorLabel.text = qsTr("导出失败")
                        return
                    }
                    root.exportJson = JSON.stringify(exported, null, 2)
                    exportArea.text = root.exportJson
                    exportDialog.open()
                }
            }
            Item {
                visible: root.hasNoProofRecords
                Layout.fillWidth: true
            }
            Button {
                text: qsTr("关闭")
                onClicked: root.close()
            }
        }
    }

    Dialog {
        id: aliasDialog
        objectName: "proofDeviceAliasDialog"
        title: qsTr("设备名称")
        modal: true
        width: 400
        anchors.centerIn: parent
        onOpened: aliasInput.forceActiveFocus()

        contentItem: ColumnLayout {
            Label {
                Layout.fillWidth: true
                text: qsTr("设备名称会随工作区同步。留空恢复默认名称。")
                wrapMode: Text.Wrap
            }
            TextField {
                id: aliasInput
                Layout.fillWidth: true
                placeholderText: qsTr("输入设备名称")
                onAccepted: aliasDialog.saveAlias()
            }
            Label {
                id: aliasError
                text: ""
                color: "#c0392b"
                visible: text.length > 0
            }
        }
        function saveAlias() {
            if (!root.settingsBackendRef.set_proof_device_alias(root.selectedDeviceId, aliasInput.text.trim())) {
                aliasError.text = qsTr("无法保存设备名称")
                return
            }
            root.refreshDeviceAliases()
            close()
        }
        onClosed: aliasError.text = ""
        footer: DialogButtonBox {
            Button {
                text: qsTr("保存")
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: aliasDialog.saveAlias()
            }
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            onRejected: aliasDialog.close()
        }
    }

    Dialog {
        id: exportDialog
        title: qsTr("证明包（包含历史正文，请确认后再分享）")
        modal: true
        width: 680
        height: 520
        anchors.centerIn: parent
        contentItem: ColumnLayout {
            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                TextArea {
                    id: exportArea
                    readOnly: true
                    wrapMode: TextArea.NoWrap
                    font.family: "monospace"
                    font.pixelSize: 12
                }
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                Button {
                    text: qsTr("复制")
                    onClicked: {
                        exportArea.selectAll()
                        exportArea.copy()
                    }
                }
                Button {
                    text: qsTr("关闭")
                    onClicked: exportDialog.close()
                }
            }
        }
    }
}
