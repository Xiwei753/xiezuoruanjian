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
