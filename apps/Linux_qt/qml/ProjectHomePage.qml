// =============================================================================
// ProjectHomePage.qml — 作品首页
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 页面）
// 职责：作品封面卡网格、新建/重命名/删除操作
// 约束：
//   - 纯展示层，业务逻辑通过 signal 传递给 main.qml
//   - 不直接操作文件系统或 Core 层
//
// Issue #827 评论 2：不再复用 CardCollectionPage。
// CardCollectionPage 会自带「作品 / x 部作品 / + 新建作品」那一整套页头，
// 而 2026-10-05 草图里作品页没有这层标题栏，也没有右上角的「+ 新建作品」按钮 ——
// 主内容从内容区左上开始直接排作品卡。所以这里改成自己的左对齐滚动网格，
// 不居中、不把卡拉宽填满一列。
//
//   [作品卡] [作品卡] [ + ]
//   [作品卡] [ + ]
//
// 「+」卡是网格里的普通成员（最后一个），跟作品卡同尺寸同间距，
// 永远跟在最后一张作品卡后面；点击只打开命名框，不直接创建作品。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt
    property var editorBackendRef: null
    property var projectBackendRef: null
    property var appState: ({})
    property var addInk: null
    property var tree: []
    property var annotationBackendRef: null

    property bool deletingProjects: false
    // 作品排序：默认最近编辑置顶，也支持按创建时间与名称排序。
    property string sortMode: "updated"

    signal openProject(string projectId)
    signal createProject()
    signal sortModeRequested(string mode)
    signal renameProjectRequested(string projectId, string title)
    signal deleteProjectsRequested(var projects)
    signal referenceTargetRequested(var target)

    readonly property var referenceSelectionRefs: {
        var refs = []
        var ids = shelf.selectedIds || []
        for (var i = 0; i < ids.length; ++i)
            refs.push({ kind: "project", projectId: String(ids[i]),
                objectId: String(ids[i]) })
        return refs
    }
    readonly property string referenceQuery: JSON.stringify(root.referenceSelectionRefs)
    readonly property var referenceNeighborRefs: referenceOverlay.rows.map(function(row) {
        return row.reference
    })
    readonly property var referenceAnchorRect: {
        var rect = shelf.selectedAnchorRect()
        if (!rect) return null
        var point = shelf.mapToItem(root, rect.x, rect.y)
        return { x: point.x, y: point.y, width: rect.width, height: rect.height }
    }

    color: Kirigami.Theme.backgroundColor

    function getProjects() {
        var projects = []
        if (!tree) return projects
        for (var i = 0; i < tree.length; i++) {
            if (tree[i].type === "project") projects.push(tree[i])
        }
        return projects
    }

    property var _cachedSummaries: ({})
    property var _projectItemIds: []
    property int _summaryScanSerial: 0
    property int _summaryScanRequestId: 0

    function applySummaries(parsed) {
        if (parsed && parsed.success === false) {
            if (editorBackendRef && editorBackendRef.log_qml) {
                editorBackendRef.log_qml("error", "project", "project_summary_read_failed",
                    "errorCode=" + String(parsed.errorCode || "")
                    + ", messageKey=" + String(parsed.messageKey || "")
                    + ", rawError=" + String(parsed.rawError || ""))
            }
            return false
        }
        if (!parsed || !Array.isArray(parsed)) {
            if (editorBackendRef && editorBackendRef.log_qml) {
                editorBackendRef.log_qml("error", "project", "project_summary_parse_failed", "summaries JSON is not an array")
            }
            return false
        }
        var map = {}
        for (var i = 0; i < parsed.length; i++) {
            map[parsed[i].projectId] = parsed[i]
        }
        root._cachedSummaries = map
        return true
    }

    function refreshSummariesSync() {
        if (!projectBackendRef) return false
        try {
            var jsonStr = projectBackendRef.get_project_summaries_json()
            return applySummaries(JSON.parse(jsonStr))
        } catch (e) {
            if (editorBackendRef && editorBackendRef.log_qml) {
                editorBackendRef.log_qml("error", "project", "project_summary_parse_failed", String(e))
            }
            return false
        }
    }

    function refreshSummaries() {
        if (!projectBackendRef) return false
        // 新后端：扫盘放到后台线程，作品页按 requestId 轮询结果；旧后端或
        // 测试桩没有异步接口时退回原同步调用。
        if (projectBackendRef.start_project_summaries_scan
                && projectBackendRef.take_project_summaries_scan_result) {
            root._summaryScanSerial += 1
            if (root._summaryScanSerial > 2147483000) root._summaryScanSerial = 1
            root._summaryScanRequestId = root._summaryScanSerial
            projectBackendRef.start_project_summaries_scan(root._summaryScanRequestId)
            if (typeof summaryScanTimer !== "undefined" && summaryScanTimer) summaryScanTimer.restart()
            return false
        }
        return refreshSummariesSync()
    }

    function pollSummariesScan() {
        if (!projectBackendRef || !projectBackendRef.take_project_summaries_scan_result) {
            if (typeof summaryScanTimer !== "undefined" && summaryScanTimer) summaryScanTimer.stop()
            return
        }
        var raw = projectBackendRef.take_project_summaries_scan_result()
        if (!raw) return
        if (typeof summaryScanTimer !== "undefined" && summaryScanTimer) summaryScanTimer.stop()
        var envelope = null
        try {
            envelope = JSON.parse(raw)
        } catch (e) {
            envelope = null
        }
        if (!envelope || Number(envelope.requestId) !== root._summaryScanRequestId)
            return
        if (root.applySummaries(envelope.result))
            root.rebuildProjectRows()
    }

    Timer {
        id: summaryScanTimer
        interval: 25
        repeat: true
        onTriggered: root.pollSummariesScan()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: shelf.pagePadding
            Layout.rightMargin: shelf.pagePadding
            Layout.topMargin: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing

            Label {
                text: qsTr("排序")
                color: Kirigami.Theme.disabledTextColor
            }

            Item { Layout.fillWidth: true }

            ComboBox {
                id: projectSortCombo
                Layout.preferredWidth: Kirigami.Units.gridUnit * 10
                Accessible.name: qsTr("排序方式")
                model: [
                    { key: "updated", label: qsTr("最近编辑") },
                    { key: "created", label: qsTr("创建时间") },
                    { key: "name", label: qsTr("作品名称") }
                ]
                textRole: "label"
                currentIndex: root.sortMode === "updated" ? 0
                            : root.sortMode === "created" ? 1 : 2
                onActivated: function(index) {
                    var mode = String(model[index].key || "updated")
                    root.sortMode = mode
                    root.sortModeRequested(mode)
                }
            }
        }

        HubCoverShelf {
            id: shelf
            objectName: "hubCoverShelf"
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: projectModel
            itemIds: root._projectItemIds
            referenceNeighborRefs: root.referenceNeighborRefs
            onDeleteRequested: function(ids) {
                root.deleteProjectsRequested(root.getProjects().filter(project => ids.includes(project.id)))
            }
    
            delegate: Loader {
                id: cardLoader
                required property string projectId
                required property string projectTitle
                required property string projectLastEdited
                required property int projectWordCount
                required property int projectVolumeCount
                required property int projectChapterCount
    
                width: shelf.cardWidth
                height: shelf.cardHeight
                sourceComponent: projectId ? projectCover : createCover
    
                Component {
                    id: projectCover
                    ProjectCard {
                        projectId: cardLoader.projectId
                        title: cardLoader.projectTitle || qsTr("未命名作品")
                        wordCount: cardLoader.projectWordCount
                        volumeCount: cardLoader.projectVolumeCount
                        chapterCount: cardLoader.projectChapterCount
                        lastEdited: cardLoader.projectLastEdited
                        selected: shelf.selectedIds.includes(projectId)
                        referenceHighlighted: shelf.isReferenceHighlighted("project", projectId)
                        referenceHighlightColor: root.dt.tertiary
                        onSelectionRequested: function(modifiers) { shelf.select(projectId, modifiers) }
                        onDeleteSelectionRequested: shelf.deleteSelection()
                        onClicked: root.openProject(projectId)
                        onRightClicked: {
                            if (!selected)
                                shelf.select(projectId, Qt.NoModifier)
                            projectContextMenu.projectId = projectId
                            projectContextMenu.projectTitle = cardLoader.projectTitle
                            projectContextMenu.popup()
                        }
                    }
                }
    
                Component {
                    id: createCover
                    HubCreateCard {
                        ink: root.addInk
                        title: qsTr("新建作品")
                        onClicked: root.createProject()
                    }
                }
            }
        }
    }

    MotionMenu {
        id: projectContextMenu
        property string projectId: ""
        property string projectTitle: ""
        MenuItem { text: qsTr("打开"); onTriggered: root.openProject(projectContextMenu.projectId) }
        MenuSeparator {}
        MenuItem { text: qsTr("重命名"); onTriggered: { renameProjectDialog.projectId = projectContextMenu.projectId; renameProjectDialog.currentTitle = projectContextMenu.projectTitle; renameProjectDialog.open() } }
        MenuItem {
            text: shelf.selectedIds.length > 1 ? qsTr("删除所选（%1）").arg(shelf.selectedIds.length) : qsTr("删除")
            palette.highlight: Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.negativeTextColor, 0.15))
            palette.text: Kirigami.Theme.negativeTextColor
            palette.highlightedText: Kirigami.Theme.negativeTextColor
            onTriggered: shelf.deleteSelection()
        }
    }

    // 与新建作品弹窗、主窗口弹窗统一：Breeze 标题栏 + DialogButtonBox 标准按钮，
    // 相对 Overlay 居中；不再用自绘标题和手排按钮行。
    MotionDialog {
        id: renameProjectDialog
        property string projectId: ""
        property string currentTitle: ""
        modal: true
        width: Kirigami.Units.gridUnit * 22
        title: qsTr("重命名作品")
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.NoButton

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Label {
                Layout.fillWidth: true
                text: qsTr("作品名称")
                elide: Text.ElideRight
            }
            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: renameField
                Layout.fillWidth: true
                text: renameProjectDialog.currentTitle
                placeholderText: qsTr("作品名称")
                onAccepted: {
                    if (text.trim() !== "") renameProjectDialog.accept()
                }
                RoundedTextSelection {
                    target: parent
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: qsTr("确定")
                highlighted: true
                enabled: renameField.text.trim() !== ""
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onOpened: {
            renameField.text = renameProjectDialog.currentTitle;
        }
        onAccepted: {
            var t = renameField.text.trim();
            if (t === "") return;
            root.renameProjectRequested(renameProjectDialog.projectId, t);
        }
    }

    ListModel { id: projectModel }
    property string _modelRowsSignature: ""

    function refreshProjects() {
        refreshSummaries()
        rebuildProjectRows()
    }

    function projectSortTime(summary, key) {
        var raw = summary && summary[key] ? String(summary[key]) : ""
        var parsed = Date.parse(raw)
        return isNaN(parsed) ? 0 : parsed
    }

    function rebuildProjectRows() {
        var projects = getProjects().slice()
        var mode = root.sortMode
        if (mode === "name") {
            projects.sort(function(a, b) {
                var byName = String(a.title || "").localeCompare(String(b.title || ""))
                if (byName !== 0) return byName
                return projectSortTime(root._cachedSummaries[b.id], "updatedAt")
                    - projectSortTime(root._cachedSummaries[a.id], "updatedAt")
            })
        } else {
            var key = mode === "created" ? "createdAt" : "updatedAt"
            projects.sort(function(a, b) {
                var byTime = projectSortTime(root._cachedSummaries[b.id], key)
                    - projectSortTime(root._cachedSummaries[a.id], key)
                if (byTime !== 0) return byTime
                return String(a.title || "").localeCompare(String(b.title || ""))
            })
        }
        root._projectItemIds = projects.map(function(project) { return project.id })
        var rows = []
        for (var i = 0; i < projects.length; i++) {
            var p = projects[i]
            var summary = root._cachedSummaries[p.id] || {}
            // Issue #827 评论 2：卷数 / 章数 / 总字数 / 最后编辑时间
            // 全部直接取 Core summary，不再跨 FFI 重算字数。
            rows.push({
                projectId: p.id,
                projectTitle: p.title || qsTr("未命名作品"),
                projectWordCount: summary.totalWordCount || 0,
                projectVolumeCount: summary.volumeCount || 0,
                projectChapterCount: summary.chapterCount || 0,
                projectLastEdited: summary.updatedAt || ""
            })
        }
        // The create cover participates in the same grid as the real covers.
        rows.push({
            projectId: "",
            projectTitle: "",
            projectWordCount: 0,
            projectVolumeCount: 0,
            projectChapterCount: 0,
            projectLastEdited: ""
        })
        // 设置/主题刷新等会让 appState 整体换一份树数组，但卡片行没变；
        // clear + append 会销毁 GridView 全部可见 delegate，这里直接跳过。
        var signature = JSON.stringify(rows)
        if (signature === root._modelRowsSignature && projectModel.count === rows.length)
            return
        root._modelRowsSignature = signature
        projectModel.clear()
        for (var r = 0; r < rows.length; r++)
            projectModel.append(rows[r])
    }

    Component.onCompleted: refreshProjects()
    onSortModeChanged: rebuildProjectRows()
    onTreeChanged: if (!deletingProjects) refreshProjects()
    onDeletingProjectsChanged: if (!deletingProjects) refreshProjects()
    ReferenceOverlay {
        id: referenceOverlay
        anchors.fill: parent
        z: 80
        annotationBackendRef: root.annotationBackendRef
        query: root.referenceQuery
        anchorRect: root.referenceAnchorRect
        overviewMode: !root.referenceAnchorRect
        drawingAllowed: root.visible && shelf.selectedIds.length > 0
        onTargetActivated: function(target) {
            root.referenceTargetRequested(target)
        }
    }

}
