import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 720
    height: 560

    ListModel {
        id: emptyModel
        property int refreshes: 0
        signal load_failed(string message)
        function set_scope_json(scope) {}
        function refresh() { refreshes += 1 }
    }

    QtObject {
        id: backend
        property string readReply: ""
        property string deleteReply: ""
        property int scans: 0
        property int removes: 0
        function list_starmap_asset_references_json(target) {
            scans += 1
            return readReply
        }
        function delete_starmap_library_asset_json(target) {
            removes += 1
            return deleteReply
        }
    }

    Sujian.StarMapLibraryPanel {
        id: panel
        width: 320
        height: parent.height
        dt: ({})
        starmapBackendRef: backend
        libraryModel: emptyModel
    }

    SignalSpy { id: changed; target: panel; signalName: "libraryChanged" }

    TestCase {
        name: "StarMapLibraryReferences"
        when: windowShown

        property string target: '{"kind":"node","assetId":"fixture"}'

        function dialog(isReference) {
            for (let i = 0; i < panel.data.length; ++i) {
                const child = panel.data[i]
                if (child.standardButtons !== undefined
                        && (isReference ? child.references !== undefined : child.text !== undefined))
                    return child
            }
            return null
        }

        function init() {
            backend.readReply = '{"success":true,"data":[]}'
            backend.deleteReply = '{"success":true,"data":true}'
            backend.scans = 0
            backend.removes = 0
            emptyModel.refreshes = 0
            changed.clear()
        }

        function cleanup() {
            const info = dialog(true)
            const error = dialog(false)
            if (info) info.close()
            if (error) error.close()
        }

        function test_failed_or_malformed_scan_skips_delete() {
            for (const reply of ["not json", "[]", '{"success":false,"rawError":"/private"}',
                                 '{"success":true,"data":{}}']) {
                backend.readReply = reply
                panel.removeAsset(target, "素材")
                compare(backend.removes, 0)
                compare(changed.count, 0)
            }
            verify(dialog(false) !== null)
            compare(dialog(false).text, "无法读取素材引用，请刷新后重试")
        }

        function test_view_refs_distinguishes_failure_from_no_refs() {
            backend.readReply = '{"success":false,"rawError":"/private"}'
            panel.showReferences(target, "素材")
            verify(dialog(false) !== null)
            tryCompare(dialog(false), "visible", true)
            verify(dialog(true) !== null)
            compare(dialog(true).visible, false)
            dialog(false).close()

            backend.readReply = '{"success":true,"data":[]}'
            panel.showReferences(target, "素材")
            tryCompare(dialog(true), "visible", true)
            compare(dialog(true).references.length, 0)
        }

        function test_referenced_asset_displays_same_snapshot_without_second_scan() {
            backend.readReply = '{"success":true,"data":[{"starmapId":"map","instanceId":"node","referenceType":"node","projectId":null}]}'
            panel.removeAsset(target, "素材")
            compare(backend.scans, 1)
            compare(backend.removes, 0)
            verify(dialog(true) !== null)
            compare(dialog(true).references.length, 1)
        }

        function test_delete_feedback_does_not_show_raw_details() {
            backend.deleteReply = '{"success":false,"rawError":"IO: /private/local/path"}'
            panel.removeAsset(target, "素材")
            compare(backend.removes, 1)
            compare(changed.count, 0)
            verify(dialog(false) !== null)
            compare(dialog(false).text, "删除素材失败，请刷新后重试")
        }

        function test_confirmed_empty_refs_and_success_refreshes_once() {
            panel.removeAsset(target, "素材")
            compare(backend.removes, 1)
            compare(backend.scans, 1)
            compare(emptyModel.refreshes, 1)
            compare(changed.count, 1)
        }
    }
}
