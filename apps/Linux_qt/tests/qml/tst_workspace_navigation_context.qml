import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    // WorkspaceBackend 事务门面的最小替身：业务状态由 Rust 侧维护，
    // 这里只模拟最少的属性/方法以验证 AppController 薄适配层的绑定与转发。
    QtObject {
        id: mockBackend
        property bool opened: true
        property string selectedId: ""
        property string route: "hub"
        property string writing_project_id: ""
        property string writing_project_title: ""
        property string starmap_id: ""
        property string starmap_title: ""
        property int hub_tab: 0
        property string app_state_json: ""
        property string lastCall: ""
        property string lastPath: ""
        property bool lastOpenExisting: false

        signal error_raised(string message)
        signal before_leave_writing_requested()

        function refreshStateJson() {
            app_state_json = JSON.stringify({
                hasWorkspace: opened,
                workspacePath: opened ? "/tmp/synthetic" : "",
                saveStatus: "",
                selected: {
                    projectId: opened ? selectedId : "",
                    volumeId: "",
                    chapterId: ""
                },
                tree: [],
                settings: { fontSize: 16, themeMode: "dark" },
                sync: { status: "not_configured" }
            })
        }

        function open_writing(projectId, projectTitle, fallbackMessage) {}
        function open_root_starmap(starmapId, starmapTitle) {}
        function open_hub(tabIndex, fallbackMessage) {}
        function restore_workspace(fallbackWorkspace, fallbackChapter, fallbackWorkbench) {}
        function save_navigation_state() {}
        function refresh_state_immediate(fallbackMessage) {}
        function refresh_selection_state(fallbackMessage) {}
        function apply_mutation_result(rawJson, fallbackMessage) { return true }
        function set_hub_tab(tabIndex) {}
        function update_starmap_title(title) {}

        function switch_workspace_transaction(fallbackMessage) {
            lastCall = "switch_workspace_transaction"
            opened = false
            route = "hub"
            writing_project_id = ""
            writing_project_title = ""
            starmap_id = ""
            starmap_title = ""
            refreshStateJson()
        }

        function create_or_open_workspace_with_path(path, openExisting, fallbackMessage) {
            lastCall = "create_or_open_workspace_with_path"
            lastPath = path
            lastOpenExisting = openExisting
            opened = true
            refreshStateJson()
        }
    }

    Sujian.AppController {
        id: app
        backend: mockBackend
    }

    TestCase {
        name: "WorkspaceNavigationContext"

        function init() {
            mockBackend.opened = true
            mockBackend.selectedId = ""
            mockBackend.route = "hub"
            mockBackend.writing_project_id = ""
            mockBackend.writing_project_title = ""
            mockBackend.starmap_id = ""
            mockBackend.starmap_title = ""
            mockBackend.hub_tab = 0
            mockBackend.lastCall = ""
            mockBackend.lastPath = ""
            mockBackend.lastOpenExisting = false
            mockBackend.refreshStateJson()
        }

        function test_switch_drops_old_route_identity_data() {
            return [{tag: "writing", route: "writing"}, {tag: "starmap", route: "starmap"}]
        }

        function test_switch_drops_old_route_identity(row) {
            mockBackend.route = row.route
            mockBackend.writing_project_id = row.route === "writing" ? "old-work" : ""
            mockBackend.writing_project_title = row.route === "writing" ? "旧作品" : ""
            mockBackend.starmap_id = row.route === "starmap" ? "old-map" : ""
            mockBackend.starmap_title = row.route === "starmap" ? "旧星图" : ""

            app.switchWorkspace()
            compare(mockBackend.lastCall, "switch_workspace_transaction")
            compare(app.route, "hub")
            compare(app.appState.hasWorkspace, false)
            compare(app.writingProjectId, "")
            compare(app.writingProjectTitle, "")
            compare(app.starmapId, "")
            compare(app.starmapTitle, "")

            mockBackend.selectedId = "new-work"
            app.createWorkspaceWithPath("/tmp/synthetic-new-workspace", false)
            compare(mockBackend.lastCall, "create_or_open_workspace_with_path")
            compare(mockBackend.lastPath, "/tmp/synthetic-new-workspace")
            compare(mockBackend.lastOpenExisting, false)
            compare(app.appState.selected.projectId, "new-work")
            compare(app.writingProjectId, "")
        }
    }
}
