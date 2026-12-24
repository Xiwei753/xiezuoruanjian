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
import org.kde.kirigami as Kirigami
import Sujian 1.0

MotionDialog {
    id: root

    property var editorBackendRef: null
    property var settingsBackendRef: null
    property var syncBackendRef: null
    property var deviceAliases: ({})
    property string chapterId: ""
    readonly property string eventDeviceId: frame ? String(frame.eventDeviceId || "") : ""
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
    property int playbackStepCount: 1
    property bool exportFailed: false
    readonly property bool useNativeReplayText: HandwritingPreferences.selection !== "default"
    onUseNativeReplayTextChanged: { if (visible) refreshReplayInk() }
    property bool replayInkReady: false
    property bool inkActive: false
    readonly property bool playbackActive: playing || (inkActive && !inkAnimation.paused)
    property real inkProgress: 0
    property bool erasingInk: false
    onInkProgressChanged: {
        if (inkActive)
            replayText.set_proof_ink_progress(erasingInk ? 1 - inkProgress : inkProgress)
    }

    function refreshReplayInk() {
        finishInk()
        replayText.configure_handwriting_font(HandwritingPreferences.handwritingSource,
                HandwritingPreferences.dynamicInk, HandwritingPreferences.durationMs)
        replayInkReady = replayText.proof_ink_available()
        if (useNativeReplayText)
            replayText.reload_plain_text(frame ? String(frame.text || "") : "")
    }

    function finishInk() {
        inkAnimation.stop()
        if (!inkActive)
            return
        inkActive = false
        replayText.clear_proof_ink()
        if (frame)
            replayText.reload_plain_text(String(frame.text || ""))
    }

    function showReplayText(previous, next, animate) {
        if (!useNativeReplayText)
            return
        const after = String(next.text || "")
        const edit = next.inkEdit
        if (replayInkReady && animate && previous && previous.valid && next.valid && !next.timelineDiscontinuity &&
                next.position === previous.position + 1 && edit && edit.text) {
            const before = String(previous.text || "")
            const visible = edit.erase ? before : after
            const offset = edit.utf16Offset
            const end = offset + edit.text.length
            // A scrub or independently restored version must never fake an edit.
            if (visible.slice(offset, end) === edit.text &&
                    visible.slice(0, offset) + visible.slice(end) === (edit.erase ? after : before)) {
                replayText.reload_plain_text(visible)
                inkProgress = 0
                erasingInk = edit.erase
                if (replayText.begin_proof_ink(edit.byteOffset, edit.text, edit.erase)) {
                    inkActive = true
                    inkAnimation.duration = Math.max(16, Math.min(playbackInterval,
                            Math.round(HandwritingPreferences.durationMs / playbackSpeed)))
                    inkAnimation.start()
                    return
                }
            }
        }
        replayText.reload_plain_text(after)
    }

    NumberAnimation {
        id: inkAnimation
        objectName: "proofInkAnimation"
        target: root
        property: "inkProgress"
        from: 0
        to: 1
        easing.type: Easing.Linear
        onFinished: root.finishInk()
    }

    Connections {
        target: HandwritingPreferences
        function onHandwritingSourceChanged() { if (root.visible) root.refreshReplayInk() }
        function onDynamicInkChanged() { if (root.visible) root.refreshReplayInk() }
    }

    title: qsTr("手写证明回放")
    modal: true
    width: parent ? Math.max(0, Math.min(760, parent.width - 24)) : 760
    height: parent ? Math.max(0, Math.min(620, parent.height - 24)) : 620
    anchors.centerIn: Overlay.overlay

    function updatePlaybackInterval() {
        var delta = nextTimestamp > currentTimestamp
                ? nextTimestamp - currentTimestamp : 260
        var target = delta / Math.max(1, playbackSpeed)
        var interval = Math.max(16, Math.min(2000, Math.round(target)))
        playbackInterval = interval
        // 极高倍速下定时器无法按毫秒级触发，按实际间隔合成多步，
        // 保持目标倍速而不拖慢播放。
        playbackStepCount = Math.max(1, Math.round(interval / Math.max(0.001, target)))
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
            const device = (frame.branches || []).find(branch => branch.deviceId === eventDeviceId)
            const name = eventDeviceId ? (deviceAlias(eventDeviceId) || deviceKind(device || ({}))) : ""
            const source = name ? qsTr("%1 · %2").arg(editSource(frame.source)).arg(name) : editSource(frame.source)
            return stamp ? qsTr("来源：%1 · 发生时间 %2").arg(source).arg(stamp)
                         : qsTr("来源：%1 · 事件时间未知").arg(source)
        }
        if (stamp)
            return qsTr("正文检查点 · 记录时间 %1").arg(stamp)
        return qsTr("起始正文")
    }

    function clearReplayFrame() {
        playing = false
        frame = null
        deviceAliases = ({})
        currentPosition = 0
        totalEvents = 0
        currentTimestamp = 0
        nextTimestamp = 0
        replayText.reload_plain_text("")
    }

    function loadFrame(position, animate) {
        finishInk()
        if (!editorBackendRef || !editorBackendRef.replay_chapter_proof_object || !chapterId)
            return false
        exportFailed = false
        var request = {"chapterId": chapterId, "autoAdvance": animate === true}
        if (position !== null && position !== undefined && position >= 0)
            request.targetIndex = position
        var next = null
        try {
            next = JSON.parse(editorBackendRef.replay_chapter_proof_object(JSON.stringify(request)))
        } catch (error) {
            // 后端未返回一帧，统一暂停并保留上一帧。
        }
        if (next && next.noProofRecords === true) {
            clearReplayFrame()
            hasNoProofRecords = true
            errorLabel.replayError = ""
            return true
        }
        hasNoProofRecords = false
        if (!next || next.valid === undefined || typeof next.position !== "number") {
            playing = false
            errorLabel.replayError = qsTr("无法读取回放数据")
            return false
        }
        deviceAliases = next.deviceAliases || ({})
        const previous = frame
        frame = next
        totalEvents = Number(next.totalEvents || 0)
        currentPosition = Number(next.position || 0)
        currentTimestamp = Number(next.timestampMs || 0)
        nextTimestamp = Number(next.nextTimestampMs || 0)
        updatePlaybackInterval()
        showReplayText(previous, next, animate === true)
        errorLabel.replayError = (next.errors && next.errors.length > 0)
                ? next.errors.join("\n") : ""
        return true
    }

    function refreshDeviceAliases() {
        const json = settingsBackendRef ? settingsBackendRef.proof_device_aliases_json() : ""
        if (json)
            deviceAliases = JSON.parse(json)
    }

    function openForChapter(chapter) {
        chapterId = String(chapter || "")
        finishInk()
        clearReplayFrame()
        exportFailed = false
        hasNoProofRecords = false
        refreshReplayInk()
        loadFrame(null)
        open()
    }

    function step(delta, animate) {
        var next = Math.max(0, Math.min(totalEvents, currentPosition + delta))
        if (next !== currentPosition)
            loadFrame(next, animate)
    }

    function pausePlayback() {
        playing = false
        if (inkActive)
            inkAnimation.pause()
    }

    function togglePlayback() {
        if (playbackActive) {
            pausePlayback()
            return
        }
        // The frame is already committed. Resume its ink before considering a
        // rewind, including when this is the last event on the timeline.
        if (inkActive && inkAnimation.paused) {
            inkAnimation.resume()
            playing = currentPosition < totalEvents
            return
        }
        if (totalEvents === 0)
            return
        // 弹窗打开显示最新正文；在末尾按播放才回到第一笔之前。
        if (currentPosition >= totalEvents && !loadFrame(0))
            return
        playing = currentPosition < totalEvents
    }

    onClosed: {
        finishInk()
        clearReplayFrame()
    }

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
            root.step(root.playbackStepCount, true)
            if (root.currentPosition >= root.totalEvents)
                root.playing = false
        }
    }

    header: Kirigami.Heading {
        text: root.title
        level: 3
        padding: 12
    }

    contentItem: ColumnLayout {
        spacing: 10

        RowLayout {
            visible: !root.hasNoProofRecords
            Layout.fillWidth: true
            spacing: 8

            Button {
                text: root.playbackActive ? qsTr("暂停") : qsTr("播放")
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
            Label {
                text: qsTr("速度")
            }
            Slider {
                Layout.preferredWidth: 120
                from: 1
                to: 32
                stepSize: 1
                snapMode: Slider.SnapAlways
                value: root.playbackSpeed
                onMoved: {
                    root.playbackSpeed = Math.round(value)
                    root.updatePlaybackInterval()
                }
            }
            Label {
                Layout.preferredWidth: 34
                horizontalAlignment: Text.AlignRight
                text: Math.round(root.playbackSpeed) + "x"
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
            Label {
                Layout.fillWidth: true
                visible: root.frame && root.frame.timelineDiscontinuity === true
                wrapMode: Text.Wrap
                text: qsTr("此步起点与上一步不同，显示当时实际记录的版本")
            }
            Button {
                text: qsTr("本步设备名称")
                visible: !!root.settingsBackendRef
                enabled: root.eventDeviceId.length > 0
                onClicked: {
                    root.pausePlayback()
                    aliasDialog.targetDeviceId = root.eventDeviceId
                    aliasInput.text = root.deviceAlias(aliasDialog.targetDeviceId)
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
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font: Kirigami.Theme.smallFont
            }
            Label {
                text: qsTr("链序号 %1").arg(root.frame ? Number(root.frame.seq || 0) : 0)
                font: Kirigami.Theme.smallFont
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
            visible: !root.hasNoProofRecords && !root.useNativeReplayText
            Layout.fillWidth: true
            Layout.fillHeight: true
            TextArea {
                selectionColor: "transparent"
                selectedTextColor: color
                id: proofText
                readOnly: true
                wrapMode: TextArea.Wrap
                text: root.frame ? String(root.frame.text || "") : ""
                placeholderText: qsTr("该章节还没有可回放的编辑事件")
                font.family: HandwritingPreferences.editorFontFamily
                font.pointSize: Kirigami.Theme.defaultFont.pointSize + 1
                RoundedTextSelection {
                    target: parent
                }
            }
        }

        Flickable {
            id: replayViewport
            visible: !root.hasNoProofRecords && root.useNativeReplayText
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: width
            contentHeight: Math.max(height, replayText.content_height)
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}

            SujianEditorItem {
                id: replayText
                width: replayViewport.width
                height: replayViewport.height
                y: replayViewport.contentY
                clip: true
                enabled: false
                editor_enabled: false
                viewport_height: height
                scroll_y: replayViewport.contentY
                font_family: HandwritingPreferences.editorFontFamily
                font_pixel_size: 15
                line_spacing: 1.3
                padding: 8
                text_color: root.dt ? root.dt.editorTextHex : "#292929"
                typing_animation_enabled: false
            }
        }

        Label {
            id: errorLabel
            property string replayError: ""
            text: root.exportFailed ? qsTr("导出失败") : replayError
            Layout.fillWidth: true
            color: root.dt ? root.dt.error : Kirigami.Theme.negativeTextColor
            wrapMode: Text.Wrap
            visible: text.length > 0
        }

        RowLayout {
            Layout.fillWidth: true
            Label {
                visible: !root.hasNoProofRecords
                Layout.fillWidth: true
                text: !root.frame || !root.frame.valid ? qsTr("本步记录校验未通过")
                      : root.frame.historyComplete === false ? qsTr("部分历史未能连续回放")
                      : qsTr("本步记录校验通过")
                color: root.frame && root.frame.valid
                       ? (root.dt ? root.dt.success : Kirigami.Theme.positiveTextColor)
                       : (root.dt ? root.dt.warning : Kirigami.Theme.neutralTextColor)
            }
            Button {
                text: qsTr("导出本步记录的证明包")
                visible: !root.hasNoProofRecords
                enabled: !root.hasNoProofRecords && !!root.editorBackendRef && !!root.frame && !!root.frame.deviceId
                onClicked: {
                    let exported
                    try {
                        exported = JSON.parse(root.editorBackendRef.export_chapter_proof_object(
                                    root.chapterId, root.frame.deviceId))
                    } catch (error) {
                        root.exportFailed = true
                        return
                    }
                    root.exportFailed = !exported || typeof exported.containsHistoricalText !== "boolean"
                    if (root.exportFailed)
                        return
                    exportArea.text = JSON.stringify(exported, null, 2)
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

    MotionDialog {
        id: aliasDialog
        property string targetDeviceId: ""
        objectName: "proofDeviceAliasDialog"
        title: qsTr("设备名称")
        modal: true
        width: 400
        anchors.centerIn: Overlay.overlay
        onOpened: aliasInput.forceActiveFocus()

        contentItem: ColumnLayout {
            Label {
                Layout.fillWidth: true
                text: qsTr("设备名称会随工作区同步。留空恢复默认名称。")
                wrapMode: Text.Wrap
            }
            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: aliasInput
                Layout.fillWidth: true
                placeholderText: qsTr("输入设备名称")
                onAccepted: aliasDialog.saveAlias()
                RoundedTextSelection {
                    target: parent
                }
            }
            Label {
                id: aliasError
                text: ""
                color: root.dt ? root.dt.error : Kirigami.Theme.negativeTextColor
                visible: text.length > 0
            }
        }
        function saveAlias() {
            if (!root.settingsBackendRef.set_proof_device_alias(targetDeviceId, aliasInput.text.trim())) {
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

    MotionDialog {
        id: exportDialog
        objectName: "proofExportDialog"
        onClosed: exportArea.clear()
        title: qsTr("证明包（包含历史正文，请确认后再分享）")
        modal: true
        width: Math.min(680, root.width)
        height: Math.min(520, root.height)
        anchors.centerIn: Overlay.overlay
        contentItem: ColumnLayout {
            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                TextArea {
                    selectionColor: "transparent"
                    selectedTextColor: color
                    id: exportArea
                    readOnly: true
                    wrapMode: TextArea.NoWrap
                    font.family: "monospace"
                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                    RoundedTextSelection {
                        target: parent
                    }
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
