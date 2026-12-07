import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 400
    height: 500

    QtObject {
        id: backend
        property var calls: []
        property bool succeeds: false
        function reorder_volumes(projectId, order) {
            calls = calls.concat([{projectId, order}])
            return JSON.stringify({success: succeeds, messageKey: "error.io", rawError: "/internal/path"})
        }
        function reorder_chapters(projectId, volumeId, order) {
            calls = calls.concat([{projectId, volumeId, order}])
            return JSON.stringify({success: succeeds, messageKey: "error.io", rawError: "/internal/path"})
        }
    }

    Sujian.WritingChapterNavigation {
        id: navigation
        anchors.fill: parent
        dt: ({})
        workspaceProjectId: "work"
        currentChapterId: "one"
        projectBackendRef: backend
        tree: [
            {id: "work", type: "project", title: "Test work"},
            {id: "first", type: "volume", projectId: "work", title: "First"},
            {id: "one", type: "chapter", projectId: "work", volumeId: "first", title: "One"},
            {id: "two", type: "chapter", projectId: "work", volumeId: "first", title: "Two"},
            {id: "second", type: "volume", projectId: "work", title: "Second"}
        ]
    }

    Connections {
        target: navigation
        ignoreUnknownSignals: true
        function onReorderFailed(messageKey) { behavior.errors = behavior.errors.concat([messageKey]) }
    }

    SignalSpy {
        id: replaySpy
        target: navigation
        signalName: "chapterReplayRequested"
    }

    SignalSpy {
        id: openSpy
        target: navigation
        signalName: "openChapter"
    }

    SignalSpy {
        id: createSpy
        target: navigation
        signalName: "createChapterRequested"
    }

    TestCase {
        id: behavior
        name: "ChapterNavigationReorder"
        when: windowShown
        property var errors: []

        function init() {
            backend.calls = []
            backend.succeeds = false
            errors = []
        }

        function test_volume_failure() {
            navigation.commitReorder("first", "volume", "first", "second", "volume", "second", true)
            compare(backend.calls, [{projectId: "work", order: "second,first"}])
            compare(errors, ["error.io"])
            compare(navigation.volumesArray()[0].id, "first")
        }

        function findVisualItem(parent, name) {
            if (parent.objectName === name)
                return parent
            for (const child of parent.children) {
                const match = findVisualItem(child, name)
                if (match)
                    return match
            }
            return null
        }

        function test_right_click_replays_the_target_chapter_without_opening_it() {
            replaySpy.clear()
            openSpy.clear()
            navigation.setVolumeExpanded("first", true)
            tryVerify(() => !!findVisualItem(navigation, "chapterRow-two"))
            const row = findVisualItem(navigation, "chapterRow-two")
            mouseClick(row, Math.round(row.width / 2), Math.round(row.height / 2), Qt.RightButton)
            const action = findChild(navigation, "chapterProofReplayAction")
            verify(action)
            tryVerify(() => action.visible)
            const menu = findChild(navigation, "writingDirectoryContextMenu")
            verify(menu)
            compare(menu.count, 4)
            compare(menu.itemAt(0), action)
            mouseClick(action)
            compare(replaySpy.count, 1)
            compare(replaySpy.signalArguments[0][0], "two")
            compare(openSpy.count, 0)
            compare(navigation.currentChapterId, "one")
        }

        function test_volume_context_menu_creates_the_right_chapter_without_reserved_rows() {
            createSpy.clear()
            const row = findVisualItem(navigation, "volumeContextRow-first")
            verify(row)
            verify(row.visible)
            mouseClick(row, Math.round(row.width / 2), Math.round(row.height / 2), Qt.RightButton)
            const action = findChild(navigation, "volumeCreateChapterAction")
            verify(action)
            tryVerify(() => action.visible)
            const menu = findChild(navigation, "writingDirectoryContextMenu")
            verify(menu)
            compare(menu.count, 4)
            compare(menu.itemAt(0), action)
            mouseClick(action)
            compare(createSpy.count, 1)
            compare(createSpy.signalArguments[0][0], "work")
            compare(createSpy.signalArguments[0][1], "first")
        }

        function test_chapter_failure() {
            navigation.commitReorder("one", "chapter", "first", "two", "chapter", "first", true)
            compare(backend.calls, [{projectId: "work", volumeId: "first", order: "two,one"}])
            compare(errors, ["error.io"])
            compare(navigation.chaptersOfVolume("first")[0].id, "one")
        }

        function test_success_and_same_position_stay_quiet() {
            backend.succeeds = true
            navigation.commitReorder("first", "volume", "first", "second", "volume", "second", false)
            compare(backend.calls.length, 0)
            navigation.commitReorder("first", "volume", "first", "second", "volume", "second", true)
            navigation.commitReorder("one", "chapter", "first", "two", "chapter", "first", true)
            compare(backend.calls.length, 2)
            compare(errors.length, 0)
        }
    }
}
