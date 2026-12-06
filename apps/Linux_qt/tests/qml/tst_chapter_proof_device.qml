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
        function replay_chapter_proof_object(raw) {
            const request = JSON.parse(raw)
            lastDeviceRequest = request.deviceId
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
                timestampMs: 1000 + position * 110,
                nextTimestampMs: 1110 + position * 110,
                text: checkpointOnly ? "imported baseline" : snapshots[position],
                branches: [{deviceId: "a-remote"}, {deviceId: "z-local"}]
            })
        }
    }

    Sujian.ProofReplayDialog {
        id: dialog
        editorBackendRef: backend
    }

    TestCase {
        name: "ChapterProofDevice"
        when: windowShown

        function cleanup() {
            dialog.close()
            backend.failPosition = -1
            backend.malformedFrame = false
            backend.failRemoteRead = false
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

        function findDeviceBox(item) {
            if (item.model && item.model.length === 2 && item.model[0] === "a-remote")
                return item
            for (const child of item.children) {
                const result = findDeviceBox(child)
                if (result)
                    return result
            }
            return null
        }

        function test_displays_actual_branch_and_does_not_stick_on_reopen() {
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            const box = findDeviceBox(dialog.contentItem)
            verify(box)
            compare(dialog.frame.deviceId, "z-local")
            compare(box.currentIndex, 1)
            compare(box.displayText, "z-local")

            box.forceActiveFocus()
            keyClick(Qt.Key_Up)
            compare(dialog.frame.deviceId, "a-remote")
            compare(box.currentIndex, 0)

            dialog.close()
            tryVerify(() => !dialog.visible)
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            compare(box.currentIndex, 1)
            compare(box.displayText, "z-local")
        }

        function test_failed_branch_switch_keeps_previous_branch_actionable() {
            dialog.openForChapter("ordinary", "")
            tryVerify(() => dialog.opened)
            const box = findDeviceBox(dialog.contentItem)
            verify(box)
            backend.failRemoteRead = true
            box.forceActiveFocus()
            keyClick(Qt.Key_Up)
            compare(backend.lastDeviceRequest, "a-remote")
            compare(box.displayText, "z-local")
            compare(dialog.frame.deviceId, "z-local")
            mouseClick(findByText(dialog.contentItem, "上一步"))
            compare(dialog.currentPosition, 3)
            compare(dialog.frame.deviceId, "z-local")
            compare(backend.lastDeviceRequest, "z-local")
            compare(box.currentIndex, 1)

            backend.failRemoteRead = false
            box.forceActiveFocus()
            keyClick(Qt.Key_Up)
            compare(dialog.frame.deviceId, "a-remote")
            compare(box.currentIndex, 0)
        }

        function test_checkpoint_only_device_is_not_mislabeled() {
            dialog.openForChapter("checkpoint", "")
            tryVerify(() => dialog.opened)
            const box = findDeviceBox(dialog.contentItem)
            verify(box)
            compare(box.currentIndex, -1)
            compare(box.displayText, "checkpoint-device")
            compare(dialog.frame.text, "imported baseline")
            verify(!findByText(dialog.contentItem, "播放").enabled)
        }
    }
}
