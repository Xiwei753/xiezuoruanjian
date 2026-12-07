import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: workspace
        property bool opened: true
        function switch_workspace() { opened = false }
        function create_workspace_with_path(path) { opened = true; return '{"success":true}' }
        function clear_last_navigation_state() {}
    }

    QtObject {
        id: project
        property string selectedId: ""
        function get_app_state() {
            return JSON.stringify({hasWorkspace: workspace.opened, tree: [],
                selected: {projectId: workspace.opened ? selectedId : "",
                           chapterId: "", volumeId: ""}})
        }
    }

    Sujian.AppController {
        id: app
        workspaceBackendRef: workspace
        projectBackendRef: project
    }

    TestCase {
        name: "WorkspaceNavigationContext"

        function test_switch_drops_old_route_identity_data() {
            return [{tag: "writing", route: "writing"}, {tag: "starmap", route: "starmap"}]
        }

        function test_switch_drops_old_route_identity(row) {
            workspace.opened = true
            app.route = row.route
            app.writingProjectId = row.route === "writing" ? "old-work" : ""
            app.writingProjectTitle = row.route === "writing" ? "旧作品" : ""
            app.starmapId = row.route === "starmap" ? "old-map" : ""
            app.starmapTitle = row.route === "starmap" ? "旧星图" : ""

            app.switchWorkspace()
            compare(app.route, "hub")
            compare(app.appState.hasWorkspace, false)
            compare(app.writingProjectId, "")
            compare(app.writingProjectTitle, "")
            compare(app.starmapId, "")
            compare(app.starmapTitle, "")

            project.selectedId = "new-work"
            app.createWorkspaceWithPath("/tmp/synthetic-new-workspace", false)
            compare(app.appState.selected.projectId, "new-work")
            compare(app.writingProjectId, "")
        }
    }
}
