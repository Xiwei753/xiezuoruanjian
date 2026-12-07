import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 720

    QtObject {
        id: backend
        property int failPosition: -1
        property bool malformedFrame: false
        property bool failRemoteRead: false
        property string lastDeviceRequest: ""
        property string localPlatform: "desktop"
        property string localClass: "desktop"
        property string remotePlatform: "harmony"
        property string remoteClass: "phone"
        property bool legacySource: false
        property string eventDeviceId: ""
        property bool emptyIncludesValid: false
        property string lastExportDevice: ""
        function export_chapter_proof_object(chapter, deviceId) {
            lastExportDevice = deviceId
            return "{}"
        }
        function replay_chapter_proof_object(raw) {
            const request = JSON.parse(raw)
            lastDeviceRequest = request.deviceId
            if (request.chapterId === "empty")
                return JSON.stringify(emptyIncludesValid ? {noProofRecords: true, valid: true}
                                                         : {noProofRecords: true})
            if (request.chapterId === "broken")
                return JSON.stringify({valid: false, errors: ["I/O break"]})
            if (failRemoteRead && request.deviceId === "a-remote")
                return JSON.stringify({ valid: false, errors: ["read error"] })
            // Core sorts branches by id, but picks the local device by default.
            const actual = request.deviceId || (request.chapterId === "checkpoint"
                         ? "checkpoint-device" : "z-local")
            const checkpointOnly = request.chapterId === "checkpoint"
            const snapshots = ["", "a", "ab", "a", "ac"]
            const position = checkpointOnly ? 0 : request.targetIndex ?? snapshots.length - 1
            if (position === failPosition)
                return malformedFrame ? "{" : JSON.stringify({ valid: false, errors: ["read error"] })
            return JSON.stringify({
                valid: true, chapterId: request.chapterId, deviceId: actual,
                position: position, totalEvents: checkpointOnly ? 0 : snapshots.length - 1,
                eventId: position > 0 ? "synthetic-" + position : "",
                deviceAliases: Object.keys(settings.aliases).length ? settings.aliases : undefined,
                eventDeviceId: position > 0 ? backend.eventDeviceId || actual : undefined,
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

    TestCase {
        name: "ChapterProofDevice"
        when: windowShown

        function cleanup() {
            dialog.close()
            backend.failPosition = -1
            backend.malformedFrame = false
            backend.failRemoteRead = false
            backend.remotePlatform = "harmony"
            backend.remoteClass = "phone"
            backend.legacySource = false
            backend.eventDeviceId = ""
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

        function test_play_from_end_rewinds_and_advances_through_edits() {
            const observed = []
            const record = () => observed.push(dialog.frame.text)
            dialog.openForChapter("ordinary", "")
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
            dialog.openForChapter("ordinary", "")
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
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            backend.failPosition = 2
            mouseClick(findByText(dialog.contentItem, "播放"))
            tryCompare(dialog, "playing", false)
            compare(dialog.currentPosition, 1)
            compare(dialog.frame.text, "a")
        }

        function test_source_shows_event_device_without_a_branch_selector() {
            backend.eventDeviceId = "a-remote"
            settings.aliases = {"z-local": "c204", "a-remote": "Pocket 2"}
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            verify(!findByText(dialog.contentItem, "设备分支"))
            compare(dialog.frame.deviceId, "z-local")
            verify(dialog.currentFrameMetadata().includes("AI 插入 · Pocket 2 ·"))
            backend.eventDeviceId = "z-local"
            verify(dialog.loadFrame(1))
            verify(dialog.currentFrameMetadata().includes("键盘输入 · c204 ·"))
        }

        function test_alias_editor_preserves_branch_identity_and_recovers_from_save_failure() {
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            const rename = findByText(dialog.contentItem, "设备名称")
            mouseClick(rename)
            const popup = findChild(dialog, "proofDeviceAliasDialog")
            verify(popup)
            tryVerify(() => popup.opened)
            const field = popup.contentItem.children.find(child => child.placeholderText === "输入设备名称")
            verify(field)
            field.text = "  <b>我的写作机</b>  "
            const save = findByText(popup.footer, "保存")
            settings.failSave = true
            mouseClick(save)
            verify(popup.opened)
            verify(findByText(popup.contentItem, "无法保存设备名称"))
            verify(dialog.currentFrameMetadata().includes("Linux 电脑"))

            settings.failSave = false
            mouseClick(save)
            tryVerify(() => !popup.visible)
            compare(settings.lastAliasDevice, "z-local")
            verify(dialog.currentFrameMetadata().includes("<b>我的写作机</b>"))
            compare(findByText(dialog.contentItem, dialog.currentFrameMetadata()).textFormat, Text.PlainText)
            findByText(dialog.contentItem, "导出证明包").clicked()
            compare(backend.lastExportDevice, "z-local")

            dialog.close()
            tryVerify(() => !dialog.visible)
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            verify(dialog.currentFrameMetadata().includes("<b>我的写作机</b>"))

            mouseClick(rename)
            tryVerify(() => popup.opened)
            compare(field.text, "<b>我的写作机</b>")
            field.text = ""
            mouseClick(save)
            tryVerify(() => !popup.visible)
            verify(dialog.currentFrameMetadata().includes("Linux 电脑"))
        }

        function test_incoming_sync_refreshes_name_without_changing_visible_frame() {
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            verify(dialog.loadFrame(2))
            const frame = dialog.frame
            settings.aliases = {"z-local": "另一端设置的名字"}
            sync.sync_action_completed()
            verify(dialog.currentFrameMetadata().includes("另一端设置的名字"))
            compare(dialog.frame, frame)
            compare(dialog.currentPosition, 2)

            settings.failRead = true
            sync.sync_action_completed()
            verify(dialog.currentFrameMetadata().includes("另一端设置的名字"))

            settings.failRead = false
            settings.aliases = ({"z-local": "回放帧收到新名称"})
            verify(dialog.loadFrame(3))
            verify(dialog.currentFrameMetadata().includes("回放帧收到新名称"))

            settings.aliases = ({})
            verify(dialog.loadFrame(4))
            verify(dialog.currentFrameMetadata().includes("Linux 电脑"))
            compare(dialog.frame.deviceId, "z-local")
        }

        function test_empty_proof_is_not_a_read_or_validation_error_data() {
            return [{tag: "explicit no records", includesValid: false},
                    {tag: "Qt adapter includes valid", includesValid: true}]
        }

        function test_empty_proof_is_not_a_read_or_validation_error(row) {
            backend.emptyIncludesValid = row.includesValid
            dialog.openForChapter("empty", "")
            tryVerify(() => dialog.opened)
            const empty = findByText(dialog.contentItem, "暂无已保存的回放记录")
            verify(empty && empty.visible)
            verify(!findByText(dialog.contentItem, "无法读取回放数据"))
            verify(!findByText(dialog.contentItem, "校验未通过或记录不完整").visible)
            verify(!findByText(dialog.contentItem, "导出证明包").enabled)
            verify(findByText(dialog.contentItem, "关闭").enabled)

            dialog.openForChapter("broken", "")
            verify(!empty.visible)
            verify(findByText(dialog.contentItem, "无法读取回放数据").visible)
            dialog.openForChapter("ordinary", "")
            verify(!empty.visible)
            verify(!findByText(dialog.contentItem, "无法读取回放数据"))
            verify(findByText(dialog.contentItem, "哈希链校验通过").visible)
            verify(findByText(dialog.contentItem, "导出证明包").enabled)
        }

        function test_source_and_exact_current_event_time() {
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            const sources = ["键盘输入", "粘贴", "删除", "AI 插入"]
            for (let position = 1; position <= sources.length; position++) {
                verify(dialog.loadFrame(position))
                const timestamp = Qt.formatDateTime(new Date(1000 + position * 110),
                                                     "yyyy-MM-dd HH:mm:ss.zzz tt")
                verify(findByText(dialog.contentItem, "来源：" + sources[position - 1] + " · Linux 电脑 · 发生时间 " + timestamp))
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
