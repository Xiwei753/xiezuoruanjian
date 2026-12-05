import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 720

    QtObject {
        id: backend
        function replay_chapter_proof_object(raw) {
            const request = JSON.parse(raw)
            // Core sorts branches by id, but picks the local device by default.
            const actual = request.deviceId || (request.chapterId === "checkpoint"
                         ? "checkpoint-device" : "z-local")
            return JSON.stringify({
                valid: true, chapterId: request.chapterId, deviceId: actual,
                position: 1, totalEvents: 1, text: actual,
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
            tryVerify(() => !dialog.visible)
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

        function test_checkpoint_only_device_is_not_mislabeled() {
            dialog.openForChapter("checkpoint", "")
            tryVerify(() => dialog.opened)
            const box = findDeviceBox(dialog.contentItem)
            verify(box)
            compare(box.currentIndex, -1)
            compare(box.displayText, "checkpoint-device")
        }
    }
}
