// =============================================================================
// WritingWorkspaceShortcuts.qml - 写作工作区的键盘快捷键
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出。只负责快捷键触发条件并转发请求，具体保存、
// 查找与替换动作仍由宿主接线。
// =============================================================================

import QtQuick

Item {
    id: root

    property bool hostVisible: false
    property var editorViewportRef: null
    property var editorControllerRef: null
    property var chapterFindRef: null

    signal saveRequested()
    signal findRequested()
    signal replaceRequested()

    Shortcut {
        sequences: [StandardKey.Save]
        enabled: root.hostVisible && root.editorViewportRef && root.editorControllerRef
            && root.editorViewportRef.editorItem.activeFocus
            && root.editorControllerRef.chapterId !== ""
            && !root.editorControllerRef.saveGuardActive()
        autoRepeat: false
        onActivated: root.saveRequested()
    }

    Shortcut {
        sequences: [StandardKey.Find]
        enabled: root.hostVisible && root.chapterFindRef && root.editorViewportRef
            && root.chapterFindRef.ready
            && (root.editorViewportRef.editorItem.activeFocus
                || root.chapterFindRef.activeFocus)
        autoRepeat: false
        onActivated: root.findRequested()
    }

    Shortcut {
        sequences: [StandardKey.Replace]
        enabled: root.hostVisible && root.chapterFindRef && root.editorViewportRef
            && root.chapterFindRef.ready
            && (root.editorViewportRef.editorItem.activeFocus
                || root.chapterFindRef.activeFocus)
        autoRepeat: false
        onActivated: root.replaceRequested()
    }
}
