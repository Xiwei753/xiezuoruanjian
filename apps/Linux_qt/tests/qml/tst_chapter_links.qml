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
        signal results_ready(string id, string page, bool append, string error)
        function search(query, scope, limit, cursor, context, append) {
            scopeUsed = scope
            const items = [
                {title: "Test map", target: {starmapId: "test-map"}},
                {title: "Test node", target: {starmapId: "test-map", nodeId: "test-node", assetId: "shared"}},
                {title: "Not a match", target: {starmapId: "test-map", edgeId: "edge"}}
            ]
            Qt.callLater(() => results_ready("test", JSON.stringify({items: items}), false, ""))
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

        function test_choose_both_reopen_follow_and_unlink() {
            dialog.openForChapter("work", "chapter-2", "Chapter Two")
            tryCompare(dialog, "visible", true)
            const field = findChild(dialog.contentItem, "annotationLinkSearchField")
            field.forceActiveFocus()
            field.text = "Test"
            keyClick(Qt.Key_Return)
            tryCompare(searchBackend, "scopeUsed", "starmaps")
            const picker = findChild(dialog.contentItem, "chapterLinkPicker")
            tryCompare(picker, "loading", false)
            compare(picker.results.length, 2)
            const add = findChild(dialog.contentItem, "confirmAnnotationLinks")
            const map = findChild(picker, "annotationLinkCandidate-test-map")
            const node = findChild(picker, "annotationLinkCandidate-test-node")
            mouseClick(map)
            mouseClick(node)
            tryCompare(add, "enabled", true)
            mouseClick(add)
            tryCompare(dialog, "picking", false)
            compare(backend.records.length, 2)
            compare(backend.records[0].source, {kind: "chapter", projectId: "work", objectId: "chapter-2"})
            compare(backend.records[0].target.objectRef.kind, "starMap")
            compare(backend.records[1].target.objectRef,
                    {kind: "nodeInstance", starmapId: "test-map", objectId: "test-node"})
            dialog.addLinks(backend.records.map(record => record.target))
            compare(backend.records.length, 2)

            dialog.close()
            dialog.openForChapter("work", "chapter-2", "Chapter Two")
            tryCompare(dialog, "visible", true)
            compare(dialog.links.length, 2)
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
            compare(dialog.links.length, 1)
            compare(backend.records[0].target.objectRef.kind, "starMap")
            dialog.close()
        }
    }
}
