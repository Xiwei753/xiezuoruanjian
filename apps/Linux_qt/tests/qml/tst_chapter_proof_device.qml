import QtQuick
import QtQuick.Controls
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 720

    QtObject {
        id: backend
        property int failPosition: -1
        property bool malformedFrame: false
        property string lastDeviceRequest: ""
        property string localPlatform: "desktop"
        property string localClass: "desktop"
        property string remotePlatform: "harmony"
        property string remoteClass: "phone"
        property bool legacySource: false
        property bool emptyIncludesValid: false
        property bool removeHistory: false
        property string lastExportDevice: ""
        property string exportResponse: "{}"
        function export_chapter_proof_object(chapter, deviceId) {
            lastExportDevice = deviceId
            return exportResponse
        }
        function replay_chapter_proof_object(raw) {
            const request = JSON.parse(raw)
            lastDeviceRequest = request.deviceId || ""
            if (backend.removeHistory || request.chapterId === "empty")
                return JSON.stringify(emptyIncludesValid ? {noProofRecords: true, valid: true}
                                                         : {noProofRecords: true})
            if (request.chapterId === "broken")
                return JSON.stringify({valid: false, errors: ["I/O break"]})
            const checkpointOnly = request.chapterId === "checkpoint"
            const snapshots = ["", "a", "ab", "a", "ac"]
            const position = checkpointOnly ? 0 : request.targetIndex ?? snapshots.length - 1
            const actual = checkpointOnly ? "checkpoint-device" : position === 2 ? "a-remote" : "z-local"
            if (position === failPosition)
                return malformedFrame ? "{" : JSON.stringify({ valid: false, errors: ["read error"] })
            return JSON.stringify({
                valid: true, chapterId: request.chapterId, deviceId: actual,
                position: position, totalEvents: checkpointOnly ? 0 : snapshots.length - 1,
                eventDeviceId: position > 0 ? actual : "",
                eventId: position > 0 ? "synthetic-" + position : "",
                deviceAliases: Object.keys(settings.aliases).length ? settings.aliases : undefined,
                source: backend.legacySource ? "foreign_enum" : ["unknown", "human_typed", "pasted", "deleted", "ai_inserted"][position],
                timestampMs: position || checkpointOnly ? 1000 + position * 110 : 0,
                nextTimestampMs: 1110 + position * 110,
                text: checkpointOnly ? "imported baseline" : snapshots[position],
                branches: [{deviceId: "a-remote", platform: remotePlatform, deviceClass: remoteClass},
                           {deviceId: "z-local", platform: localPlatform, deviceClass: localClass}]
            })
        }
    }

    QtObject {
        id: sync
        signal sync_action_completed()
    }

    QtObject {
        id: settings
        property var aliases: ({})
        property bool failSave: false
        property bool failRead: false
        property string lastAliasDevice: ""
        function proof_device_aliases_json() {
            return failRead ? "" : JSON.stringify(aliases)
        }
        function set_proof_device_alias(deviceId, alias) {
            lastAliasDevice = deviceId
            if (failSave)
                return false
            if (alias)
                aliases[deviceId] = alias
            else
                delete aliases[deviceId]
            return true
        }
    }

    Sujian.ProofReplayDialog {
        id: dialog
        editorBackendRef: backend
        settingsBackendRef: settings
        syncBackendRef: sync
    }

    Component {
        id: narrowWindow
        Window {
            width: 620
            height: 480
            visible: true
            property alias replay: narrowReplay
            Sujian.ProofReplayDialog {
                id: narrowReplay
                parent: Overlay.overlay
                editorBackendRef: backend
                settingsBackendRef: settings
                syncBackendRef: sync
            }
        }
    }

    TestCase {
        name: "ChapterProofDevice"
        when: windowShown

        function cleanup() {
            dialog.close()
            backend.failPosition = -1
            backend.removeHistory = false
            backend.exportResponse = "{}"
            backend.malformedFrame = false
            backend.remotePlatform = "harmony"
            backend.remoteClass = "phone"
            backend.legacySource = false
            settings.aliases = ({})
            settings.failSave = false
            settings.failRead = false
            tryVerify(() => !dialog.visible)
        }

        function findByText(item, text) {
            if (item.text === text)
                return item
            for (const child of item.children) {
                const result = findByText(child, text)
                if (result)
                    return result
            }
            return null
        }

        function test_pause_during_last_ink_freezes_and_resumes_without_rewind() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            compare(dialog.currentPosition, dialog.totalEvents)
            const ink = findChild(dialog, "proofInkAnimation")
            verify(ink)
            // Drive the production animation without requiring a local TTF.
            const oldDuration = ink.duration
            try {
                ink.duration = 700
                dialog.inkActive = true
                ink.start()
                tryVerify(() => dialog.inkProgress > 0 && dialog.inkProgress < 1)
                mouseClick(findByText(dialog.contentItem, qsTr("暂停")))
                const frozen = dialog.inkProgress
                wait(120)
                compare(dialog.currentPosition, dialog.totalEvents)
                compare(dialog.inkActive, true)
                compare(dialog.playing, false)
                compare(dialog.inkProgress, frozen)
                mouseClick(findByText(dialog.contentItem, qsTr("播放")))
                compare(dialog.currentPosition, dialog.totalEvents)
                tryCompare(dialog, "inkActive", false)
                compare(dialog.inkProgress, 1)
            } finally {
                dialog.finishInk()
                ink.duration = oldDuration
            }
        }

        function test_replay_controls_stay_visible_in_short_window() {
            const window = createTemporaryObject(narrowWindow, null)
            const replay = window.replay
            replay.openForChapter("ordinary")
            tryVerify(() => replay.opened)
            verify(replay.x >= 0)
            verify(replay.y >= 0)
            verify(replay.x + replay.width <= window.width)
            verify(replay.y + replay.height <= window.height)
            const closeButton = findByText(replay.contentItem, "关闭")
            const bottom = closeButton.mapToItem(replay.parent, closeButton.width, closeButton.height)
            verify(bottom.x <= window.width && bottom.y <= window.height)
            mouseClick(closeButton)
            tryVerify(() => !replay.visible)
        }

        function test_export_controls_stay_visible_after_host_resize() {
            const window = createTemporaryObject(narrowWindow, null, {width: 850, height: 720})
            const replay = window.replay
            backend.exportResponse = JSON.stringify({containsHistoricalText: true, fixture: "saved text"})
            replay.openForChapter("ordinary")
            tryVerify(() => replay.opened)
            const launch = findByText(replay.contentItem, "导出本步记录的证明包")
            mouseClick(launch)
            const popup = findChild(replay, "proofExportDialog")
            verify(popup)
            tryVerify(() => popup.opened)
            window.width = 620
            window.height = 480
            const close = findByText(popup.contentItem, "关闭")
            const copy = findByText(popup.contentItem, "复制")
            const fits = (button) => {
                const top = button.mapToItem(window.contentItem, 0, 0)
                const bottom = button.mapToItem(window.contentItem, button.width, button.height)
                return top.x >= 0 && top.y >= 0 && bottom.x <= window.width && bottom.y <= window.height
            }
            tryVerify(() => fits(copy) && fits(close), 900)
            mouseClick(close)
            tryVerify(() => !popup.visible)
            verify(replay.visible)
        }

        function test_play_from_end_rewinds_and_advances_through_edits() {
            const observed = []
            const record = () => observed.push(dialog.frame.text)
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            compare(dialog.currentPosition, 4)
            compare(dialog.frame.text, "ac")
            dialog.frameChanged.connect(record)
            try {
                mouseClick(findByText(dialog.contentItem, "播放"))
                compare(dialog.currentPosition, 0)
                compare(dialog.frame.text, "")
                verify(dialog.playing)
                tryCompare(dialog, "playing", false)
                compare(dialog.currentPosition, 4)
                compare(observed, ["", "a", "ab", "a", "ac"])
            } finally {
                dialog.frameChanged.disconnect(record)
            }
        }

        function test_resume_and_pause_without_rewind() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            dialog.loadFrame(2)
            mouseClick(findByText(dialog.contentItem, "播放"))
            compare(dialog.currentPosition, 2)
            verify(dialog.playing)
            mouseClick(findByText(dialog.contentItem, "暂停"))
            verify(!dialog.playing)
            compare(dialog.frame.text, "ab")
        }

        function test_invalid_read_stops_without_discarding_frame_data() {
            return [{tag: "backend error envelope", malformed: false},
                    {tag: "malformed response", malformed: true}]
        }

        function test_invalid_read_stops_without_discarding_frame(row) {
            backend.malformedFrame = row.malformed
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            backend.failPosition = 2
            mouseClick(findByText(dialog.contentItem, "播放"))
            tryCompare(dialog, "playing", false)
            compare(dialog.currentPosition, 1)
            compare(dialog.frame.text, "a")
        }

        function test_source_changes_with_step_without_changing_request_scope() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            compare(backend.lastDeviceRequest, "")
            compare(dialog.eventDeviceId, "z-local")
            verify(dialog.loadFrame(2))
            compare(dialog.eventDeviceId, "a-remote")
            verify(dialog.currentFrameMetadata().includes("鸿蒙手机"))
            verify(dialog.loadFrame(3))
            compare(dialog.eventDeviceId, "z-local")
            verify(dialog.currentFrameMetadata().includes("Linux 电脑"))
            compare(backend.lastDeviceRequest, "")
        }

        function test_checkpoint_has_no_edit_source() {
            dialog.openForChapter("checkpoint")
            tryVerify(() => dialog.opened)
            verify(!dialog.eventDeviceId)
            verify(!findByText(dialog.contentItem, "播放").enabled)
            const timestamp = Qt.formatDateTime(new Date(1000), "yyyy-MM-dd HH:mm:ss.zzz tt")
            verify(findByText(dialog.contentItem, "正文检查点 · 记录时间 " + timestamp))
        }

        function test_name_from_sync_does_not_change_the_visible_step() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            verify(dialog.loadFrame(2))
            const shown = dialog.frame
            settings.aliases = {"a-remote": "<b>口袋</b>"}
            sync.sync_action_completed()
            const label = findByText(dialog.contentItem, dialog.currentFrameMetadata())
            verify(label.text.includes("<b>口袋</b>"))
            compare(label.textFormat, Text.PlainText)
            compare(dialog.frame, shown)
            compare(dialog.currentPosition, 2)
            findByText(dialog.contentItem, "导出本步记录的证明包").clicked()
            compare(backend.lastExportDevice, "a-remote")
        }

        function test_history_removed_while_dialog_open_clears_the_previous_frame() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            verify(dialog.frame !== null)
            verify(dialog.totalEvents > 0)
            backend.removeHistory = true
            verify(dialog.loadFrame(0))
            compare(dialog.hasNoProofRecords, true)
            compare(dialog.frame, null)
            compare(dialog.totalEvents, 0)
            compare(dialog.currentPosition, 0)
            compare(dialog.playing, false)
            const empty = findByText(dialog.contentItem, "暂无已保存的回放记录")
            verify(empty && empty.visible)
        }

        function test_empty_proof_is_not_a_read_or_validation_error_data() {
            return [{tag: "explicit no records", includesValid: false},
                    {tag: "Qt adapter includes valid", includesValid: true}]
        }

        function test_empty_proof_is_not_a_read_or_validation_error(row) {
            backend.emptyIncludesValid = row.includesValid
            dialog.openForChapter("empty")
            tryVerify(() => dialog.opened)
            const empty = findByText(dialog.contentItem, "暂无已保存的回放记录")
            verify(empty && empty.visible)
            verify(!findByText(dialog.contentItem, "无法读取回放数据"))
            verify(!findByText(dialog.contentItem, "本步记录校验未通过").visible)
            verify(!findByText(dialog.contentItem, "导出本步记录的证明包").enabled)
            verify(findByText(dialog.contentItem, "关闭").enabled)

            dialog.openForChapter("broken")
            verify(!empty.visible)
            verify(findByText(dialog.contentItem, "无法读取回放数据").visible)
            dialog.openForChapter("ordinary")
            verify(!empty.visible)
            verify(!findByText(dialog.contentItem, "无法读取回放数据"))
            verify(findByText(dialog.contentItem, "本步记录校验通过").visible)
            verify(findByText(dialog.contentItem, "导出本步记录的证明包").enabled)
        }

        function test_successful_export_clears_stale_failure() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            const button = findByText(dialog.contentItem, "导出本步记录的证明包")
            button.clicked()
            verify(findByText(dialog.contentItem, "导出失败").visible)
            backend.exportResponse = JSON.stringify({containsHistoricalText: true})
            button.clicked()
            verify(!findByText(dialog.contentItem, "导出失败"))
        }

        function test_source_and_exact_current_event_time() {
            dialog.openForChapter("ordinary")
            tryVerify(() => dialog.opened)
            const sources = ["键盘输入", "粘贴", "删除", "AI 插入"]
            for (let position = 1; position <= sources.length; position++) {
                verify(dialog.loadFrame(position))
                const timestamp = Qt.formatDateTime(new Date(1000 + position * 110),
                                                     "yyyy-MM-dd HH:mm:ss.zzz tt")
                verify(findByText(dialog.contentItem, "来源：" + sources[position - 1] + (position === 2 ? " · 鸿蒙手机" : " · Linux 电脑") + " · 发生时间 " + timestamp))
            }
            backend.legacySource = true
            verify(dialog.loadFrame(1))
            const timestamp = Qt.formatDateTime(new Date(1110), "yyyy-MM-dd HH:mm:ss.zzz tt")
            verify(findByText(dialog.contentItem, "来源：未知 · Linux 电脑 · 发生时间 " + timestamp))
            verify(dialog.loadFrame(0))
            verify(findByText(dialog.contentItem, "起始正文"))
        }
    }
}
