import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 480
    height: 500

    QtObject {
        id: backend
        property string anchorResponse: ""
        property int createCalls: 0
        property var bindingTargets: []

        function get_chapter_annotations_json(projectId, chapterId, revision, text, baselineId) {
            return JSON.stringify({success: true, data: {anchors: []}})
        }

        function create_text_anchor_json(projectId, chapterId, start, end, revision, text) {
            createCalls++
            return anchorResponse
        }

        function set_tag_bindings_json(projectId, target, tags) {
            bindingTargets = bindingTargets.concat([JSON.parse(target)])
            return JSON.stringify({success: true, data: []})
        }

        function list_tags_json(projectId) {
            return JSON.stringify({success: true, data: []})
        }

        function list_bindings_for_target_json(projectId, target) {
            return JSON.stringify({success: true, data: []})
        }

        function list_links_for_source_json(target) {
            return JSON.stringify({success: true, data: []})
        }

        function find_backlinks_json(target) {
            return JSON.stringify({success: true, data: []})
        }
    }

    Sujian.TagsPanel {
        id: panel
        anchors.fill: parent
        visible: false
        dt: ({})
        annotationBackendRef: backend
        projectId: "work"
        chapterId: "chapter"
        targetRef: ({kind: "chapter", projectId: "work", objectId: "chapter"})
        allowSelectionAnchor: true
        chapterText: "abc"
        textRevision: 1
    }

    SignalSpy { id: picker; target: panel; signalName: "linkPickerRequested" }

    TestCase {
        name: "TagsSelectionAnchor"
        when: windowShown

        function init() {
            panel.selectionStartByte = 0
            panel.selectionEndByte = 2
            panel.selectionAnchorKey = ""
            panel.selectionAnchorRef = null
            panel.errorText = ""
            panel.draftTagIds = ["tag"]
            backend.createCalls = 0
            backend.bindingTargets = []
            backend.anchorResponse = JSON.stringify({success: false, rawError: "anchor failed"})
            picker.clear()
        }

        function test_failed_anchor_never_applies_tags_to_chapter() {
            panel.applyTags()
            compare(backend.createCalls, 1)
            compare(backend.bindingTargets.length, 0)
            compare(panel.errorText, "anchor failed")
        }

        function test_failed_anchor_never_opens_chapter_link_picker() {
            panel.openLinkPicker(null)
            compare(backend.createCalls, 1)
            compare(picker.count, 0)
            compare(panel.errorText, "anchor failed")
        }

        function test_missing_anchor_id_never_falls_back() {
            backend.anchorResponse = JSON.stringify({success: true, data: {}})
            panel.applyTags()
            compare(backend.bindingTargets.length, 0)
            verify(panel.errorText.length > 0)
        }

        function test_successful_anchor_targets_selection() {
            backend.anchorResponse = JSON.stringify({success: true, data: {anchorId: "anchor"}})
            panel.applyTags()
            compare(backend.bindingTargets.length, 1)
            compare(backend.bindingTargets[0].kind, "textAnchor")
            compare(backend.bindingTargets[0].objectId, "anchor")
            panel.openLinkPicker(null)
            compare(picker.count, 1)
            compare(picker.signalArguments[0][0].objectId, "anchor")
        }

        function test_no_selection_still_targets_chapter() {
            panel.selectionEndByte = 0
            panel.applyTags()
            compare(backend.createCalls, 0)
            compare(backend.bindingTargets.length, 1)
            compare(backend.bindingTargets[0].kind, "chapter")
            compare(backend.bindingTargets[0].objectId, "chapter")
        }
    }
}
