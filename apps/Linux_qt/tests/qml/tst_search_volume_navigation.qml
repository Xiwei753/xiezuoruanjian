import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: windowMock
        property var appState: ({
            tree: [
                {type: "project", id: "work", title: "Work"},
                {type: "volume", id: "second", projectId: "work", title: "Second"}
            ]
        })
        function preSyncBarrier(done) { done(true) }
    }

    QtObject {
        id: appMock
        property bool inWriting: false
        property bool inStarmap: false
        property string requestedProject: ""
        function openWriting(projectId, title) { requestedProject = projectId }
    }

    QtObject {
        id: workspaceMock
        property string workspaceProjectId: ""
        property var revealedVolumes: []
        property bool revealSucceeds: true
        function revealAnnotationVolume(volumeId) {
            revealedVolumes = revealedVolumes.concat([volumeId])
            return revealSucceeds
        }
        function requestSearchReveal(pId, vId, cId, start, end, selectText) {
            testCase.fail("Volume results must not open a chapter")
            return false
        }
    }

    QtObject {
        id: loaderMock
        property var item: null
    }

    QtObject {
        id: overlayMock
        property bool visible: true
        property string message: ""
        function close() {
            visible = false
            navigation.invalidateSearchNavigation()
        }
        function showMessage(value) { message = value }
    }

    Sujian.SearchNavigationController {
        id: navigation
        windowRef: windowMock
        appControllerRef: appMock
        writingWorkspaceLoaderRef: loaderMock
        globalSearchOverlayRef: overlayMock
    }

    TestCase {
        id: testCase
        name: "SearchVolumeNavigation"

        function init() {
            navigation.invalidateSearchNavigation()
            loaderMock.item = null
            workspaceMock.workspaceProjectId = ""
            workspaceMock.revealedVolumes = []
            workspaceMock.revealSucceeds = true
            appMock.requestedProject = ""
            appMock.inWriting = false
            overlayMock.visible = true
            overlayMock.message = ""
        }

        function volumeSearchResult() {
            return {
                scope: "volumeTitle", title: "Second",
                target: {projectId: "work", volumeId: "second"}
            }
        }

        function test_current_project_reveals_volume() {
            appMock.inWriting = true
            workspaceMock.workspaceProjectId = "work"
            loaderMock.item = workspaceMock
            verify(navigation.navigateToSearchResult(volumeSearchResult()))
            compare(appMock.requestedProject, "work")
            compare(workspaceMock.revealedVolumes, ["second"])
            verify(!overlayMock.visible)
            compare(navigation.pendingSearchReveal, null)
        }

        function test_waits_for_target_workspace() {
            workspaceMock.workspaceProjectId = "old-work"
            loaderMock.item = workspaceMock
            verify(navigation.navigateToSearchResult(volumeSearchResult()))
            compare(appMock.requestedProject, "work")
            compare(workspaceMock.revealedVolumes.length, 0)
            verify(overlayMock.visible)
            workspaceMock.workspaceProjectId = "work"
            navigation.handleWritingWorkspaceReady()
            compare(workspaceMock.revealedVolumes, ["second"])
            verify(!overlayMock.visible)
        }

        function test_waits_for_loader_then_reveals() {
            verify(navigation.navigateToSearchResult(volumeSearchResult()))
            verify(overlayMock.visible)
            workspaceMock.workspaceProjectId = "work"
            loaderMock.item = workspaceMock
            navigation.handleWritingWorkspaceReady()
            compare(workspaceMock.revealedVolumes, ["second"])
            verify(!overlayMock.visible)
        }

        function test_waits_for_loader_and_cancels_on_close() {
            verify(navigation.navigateToSearchResult(volumeSearchResult()))
            verify(overlayMock.visible)
            verify(navigation.pendingSearchReveal !== null)
            overlayMock.close()
            workspaceMock.workspaceProjectId = "work"
            loaderMock.item = workspaceMock
            navigation.handleWritingWorkspaceReady()
            compare(workspaceMock.revealedVolumes.length, 0)
            compare(navigation.pendingSearchReveal, null)
        }

        function test_failed_reveal_keeps_search_open() {
            workspaceMock.workspaceProjectId = "work"
            workspaceMock.revealSucceeds = false
            loaderMock.item = workspaceMock
            verify(navigation.navigateToSearchResult(volumeSearchResult()))
            compare(workspaceMock.revealedVolumes, ["second"])
            verify(overlayMock.visible)
            navigation.handleWritingWorkspaceReady()
            verify(overlayMock.visible)
            verify(overlayMock.message.length > 0)
            compare(navigation.pendingSearchReveal, null)
        }
    }
}
