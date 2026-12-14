import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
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
        id: linksSpy
        target: navigation
        signalName: "chapterLinksRequested"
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

        function test_reveal_linked_volume_expands_without_opening_a_chapter() {
            openSpy.clear()
            navigation.setVolumeExpanded("second", false)
            verify(navigation.revealVolume("second"))
            verify(navigation.isVolumeExpanded("second"))
            verify(!navigation.revealVolume("missing"))
            compare(navigation.currentChapterId, "one")
            compare(openSpy.count, 0)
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
            compare(menu.count, 5)
            compare(menu.itemAt(0), action)
            mouseClick(action)
            compare(replaySpy.count, 1)
            compare(replaySpy.signalArguments[0][0], "two")
            compare(openSpy.count, 0)
            compare(navigation.currentChapterId, "one")
        }

        function test_right_click_links_an_inactive_chapter() {
            linksSpy.clear()
            openSpy.clear()
            navigation.setVolumeExpanded("first", true)
            tryVerify(() => !!findVisualItem(navigation, "chapterRow-two"))
            const row = findVisualItem(navigation, "chapterRow-two")
            for (let i = 0; i < 2; ++i) {
                mouseClick(row, row.width / 2, row.height / 2, Qt.RightButton)
                const menu = findChild(navigation, "writingDirectoryContextMenu")
                tryCompare(menu, "count", 5)
                const action = menu.itemAt(1)
                compare(action.objectName, "chapterLinksAction")
                tryVerify(() => action.visible && action.height > 0)
                mouseClick(action)
                compare(linksSpy.count, i + 1)
                compare(Array.from(linksSpy.signalArguments[i]), ["work", "two", "Two"])
                tryCompare(menu, "visible", false)
            }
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

        function test_primary_click_still_expands_volume_and_opens_chapter() {
            navigation.setVolumeExpanded("first", false)
            openSpy.clear()
            const volume = findVisualItem(navigation, "volumeContextRow-first")
            verify(volume)
            mouseClick(volume, 55, volume.height / 2, Qt.LeftButton)
            verify(navigation.isVolumeExpanded("first"))
            tryVerify(() => !!findVisualItem(navigation, "chapterRow-two"))
            const chapter = findVisualItem(navigation, "chapterRow-two")
            mouseClick(chapter, 24, chapter.height / 2, Qt.LeftButton)
            compare(openSpy.count, 1)
            compare(openSpy.signalArguments[0][2], "two")
            compare(backend.calls.length, 0)
        }

        function beginLongChapterDrag() {
            const original = navigation.tree
            const expanded = navigation.volumeExpandedMap
            const height = fixture.height
            try {
                const dragHeight = 265
                fixture.height = dragHeight
                navigation.tree = [original[0], original[1]].concat(
                    Array.from({length: 23}, (_, i) => ({
                        id: "c" + i, type: "chapter", projectId: "work",
                        volumeId: "first", title: "Chapter " + i
                    }))
                )
                navigation.setVolumeExpanded("first", true)
                const list = findVisualItem(navigation, "chapterDirectoryView")
                verify(list)
                // X11 may deliver the resized viewport a frame after the fixture.
                tryVerify(() => list.height > 0 && list.height < dragHeight)
                list.forceLayout()
                list.positionViewAtEnd()
                const indicator = findVisualItem(list, "chapterDropIndicator")
                verify(indicator)
                const last = findVisualItem(list, "chapterRow-c22")
                verify(last)
                const from = last.mapToItem(list, 12, last.height / 2)
                verify(from.y >= 0 && from.y < list.height)
                openSpy.clear()
                mousePress(list, from.x, from.y, Qt.LeftButton)
                mouseMove(list, from.x, from.y - 16)
                verify(navigation.dragActive)
                return {list, indicator, x: from.x, original, expanded, height}
            } catch (error) {
                navigation.tree = original
                navigation.volumeExpandedMap = expanded
                fixture.height = height
                throw error
            }
        }

        function endLongChapterDrag(state) {
            if (navigation.dragActive)
                mouseRelease(navigation, 4, 4, Qt.LeftButton)
            navigation.tree = state.original
            navigation.volumeExpandedMap = state.expanded
            fixture.height = state.height
        }

        function verifyDropOrder() {
            tryVerify(() => backend.calls.length === 1)
            const ids = backend.calls[0].order.split(",")
            compare(ids.length, 23)
            verify(ids.indexOf("c22") <= 16)
            compare(openSpy.count, 0)
            return ids
        }

        function test_drag_holds_grab_and_indicator_while_scrolling_past_six_chapters() {
            const state = beginLongChapterDrag()
            try {
                const before = state.list.contentY
                mouseMove(state.list, state.x, 7)
                // No further pointer input: keep scrolling even after the source row
                // leaves the viewport, and keep the insertion line visible.
                tryVerify(() => state.list.contentY < before - navigation.chapterRowHeight * 7)
                verify(navigation.dragActive)
                verify(state.indicator.visible)
                verify(state.indicator.y >= 0 && state.indicator.y + state.indicator.height <= state.list.height)
                const target = navigation.dropTargetId
                const after = navigation.dropInsertAfter
                mouseRelease(state.list, state.x, 7, Qt.LeftButton)
                const ids = verifyDropOrder()
                compare(ids.indexOf("c22"), target === "first" ? 0 : ids.indexOf(target) + (after ? 1 : -1))
            } finally {
                endLongChapterDrag(state)
            }
        }

        function test_drag_updates_with_wheel_without_moving_pointer_and_cancels_outside() {
            const state = beginLongChapterDrag()
            try {
                const y = Math.round(state.list.height / 2)
                mouseMove(state.list, state.x, y)
                const before = state.list.contentY
                const target = navigation.dropTargetId
                mouseWheel(state.list, state.x, y, 0, 360, Qt.NoButton, Qt.NoModifier)
                tryVerify(() => state.list.contentY < before
                          && navigation.dropTargetId !== "" && navigation.dropTargetId !== target)
                verify(state.indicator.visible)
                mouseMove(navigation, state.x, 4)
                verify(!state.indicator.visible)
                compare(navigation.dropTargetId, "")
                mouseRelease(navigation, state.x, 4, Qt.LeftButton)
                wait(20)
                compare(backend.calls.length, 0)
                compare(openSpy.count, 0)
            } finally {
                endLongChapterDrag(state)
            }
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
