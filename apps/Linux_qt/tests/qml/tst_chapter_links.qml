import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 800
    height: 620

    QtObject {
        id: backend
        property var records: []
        property bool missing: false

        function ok(data) { return JSON.stringify({success: true, data: data}) }
        function list_links_for_source_json(source) {
            return ok(records.filter(record => record.source.objectId === JSON.parse(source).objectId))
        }
        function annotation_reference_titles_json(refs) {
            return ok(JSON.parse(refs).map(ref => ref.objectId))
        }
        function create_link_json(source, target) {
            const record = {linkId: "link-" + records.length, source: JSON.parse(source),
                            target: JSON.parse(target)}
            records = records.concat([record])
            return ok(record)
        }
        function delete_link_json(projectId, id) {
            records = records.filter(record => record.linkId !== id)
            return ok(true)
        }
        function resolve_link_json(target) {
            return ok({state: missing ? "missing" : "exists", target: JSON.parse(target)})
        }
    }

    QtObject {
        id: searchBackend
        property string scopeUsed: ""
        property string cursorUsed: ""
        signal results_ready(string id, string page, bool append, string error)
        function search(query, scope, limit, cursor, context, append) {
            scopeUsed = scope
            cursorUsed = cursor
            const items = [
                {title: "Test map", target: {starmapId: "test-map"}},
                {title: "Test node", target: {starmapId: "test-map", nodeId: "test-node"}},
                {title: "Other chapter", scope: "chapterTitle",
                    target: {projectId: "other-work", chapterId: "other-chapter"}},
                {title: "Other chapter body", scope: "chapterBody",
                    target: {projectId: "other-work", chapterId: "other-chapter"}},
                {title: "Other volume", target: {projectId: "other-work", volumeId: "other-volume"}},
                {title: "Other work", target: {projectId: "other-work"}},
                {title: "Registered name", objectId: "annotation:other-work:entry:name",
                    scope: "annotationEntry", target: {projectId: "other-work"}},
                {title: "Not a match", target: {starmapId: "test-map", edgeId: "edge"}},
                {title: "Tag", scope: "annotationTag", target: {projectId: "other-work"}}
            ]
            const page = append ? {items: items.slice(3)}
                : {items: items.slice(0, 3), nextCursor: "second-page"}
            Qt.callLater(() => results_ready("test", JSON.stringify(page), append, ""))
            return "test"
        }
    }

    Sujian.ChapterLinksDialog {
        id: dialog
        dt: ({})
        annotationBackendRef: backend
        searchBackendRef: searchBackend
    }

    SignalSpy { id: opened; target: dialog; signalName: "targetRequested" }

    TestCase {
        name: "ChapterLinks"
        when: windowShown

        function clickCandidate(picker, view, objectId) {
            // Scroll the actual result into view before interacting with its delegate.
            const index = picker.results.findIndex(row =>
                picker.targetForResult(row)?.objectRef.objectId === objectId)
            verify(index >= 0, objectId)
            view.forceLayout()
            view.positionViewAtIndex(index, ListView.Center)
            tryVerify(() => view.itemAtIndex(index)?.objectName ===
                      "annotationLinkCandidate-" + objectId)
            mouseClick(view.itemAtIndex(index))
        }

        function test_cancel_closes_link_dialog_directly() {
            dialog.openForChapter("work", "cancel-test", "Cancel")
            tryCompare(dialog, "visible", true)
            mouseClick(findChild(dialog.contentItem, "cancelAnnotationLinks"))
            tryCompare(dialog, "visible", false)
            compare(backend.records.length, 0)
        }

        function test_choose_mixed_reopen_follow_and_unlink() {
            dialog.openForChapter("work", "chapter-2", "Chapter Two")
            tryCompare(dialog, "visible", true)
            const field = findChild(dialog.contentItem, "annotationLinkSearchField")
            field.forceActiveFocus()
            field.text = "Test"
            keyClick(Qt.Key_Return)
            tryCompare(searchBackend, "scopeUsed", "all")
            const picker = findChild(dialog.contentItem, "chapterLinkPicker")
            tryCompare(picker, "loading", false)
            compare(picker.results.length, 3)
            const add = findChild(dialog.contentItem, "confirmAnnotationLinks")
            const firstName = "annotationLinkCandidate-test-map"
            tryVerify(() => !!findChild(picker, firstName))
            const resultsView = findChild(picker, firstName).ListView.view
            clickCandidate(picker, resultsView, "test-map")
            clickCandidate(picker, resultsView, "test-node")
            mouseClick(findChild(picker, "moreAnnotationLinkResults"))
            tryCompare(searchBackend, "cursorUsed", "second-page")
            tryCompare(picker, "loading", false)
            compare(picker.results.length, 6)
            compare(picker.selectedTargets.length, 2)
            clickCandidate(picker, resultsView, "other-chapter")
            tryCompare(add, "enabled", true)
            mouseClick(add)
            tryCompare(dialog, "picking", false)
            compare(backend.records.length, 3)
            compare(backend.records[0].source, {kind: "chapter", projectId: "work", objectId: "chapter-2"})
            compare(backend.records[0].target.objectRef.kind, "starMap")
            compare(backend.records[1].target.objectRef,
                    {kind: "nodeInstance", starmapId: "test-map", objectId: "test-node"})
            compare(backend.records[2].target.objectRef,
                    {kind: "chapter", projectId: "other-work", objectId: "other-chapter"})
            dialog.addLinks(backend.records.map(record => record.target))
            compare(backend.records.length, 3)

            dialog.close()
            dialog.openForChapter("work", "chapter-2", "Chapter Two")
            tryCompare(dialog, "visible", true)
            compare(dialog.links.length, 3)
            const openNode = findChild(dialog.contentItem, "openChapterLink-1")
            backend.missing = true
            mouseClick(openNode)
            compare(opened.count, 0)
            verify(dialog.errorText.length > 0)
            backend.missing = false
            mouseClick(openNode)
            compare(opened.count, 1)
            compare(opened.signalArguments[0][0].objectRef.objectId, "test-node")
            dialog.navigating = false

            const remove = findChild(dialog.contentItem, "removeChapterLink-1")
            mouseClick(remove)
            tryCompare(dialog, "links", backend.records)
            compare(dialog.links.length, 2)
            compare(backend.records[0].target.objectRef.kind, "starMap")
            dialog.close()
        }
    }
}
