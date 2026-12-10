import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Dialog {
    id: root

    required property var dt
    property var annotationBackendRef: null
    property var searchBackendRef: null
    property var sourceRef: null
    property var links: []
    property var referenceTitles: []
    property string errorText: ""
    property bool picking: false
    property bool navigating: false

    signal targetRequested(var target)
    signal linkRecordsChanged()

    modal: true
    closePolicy: navigating ? Popup.NoAutoClose : Popup.CloseOnEscape
    anchors.centerIn: Overlay.overlay
    width: Math.min(620, Overlay.overlay ? Overlay.overlay.width - 32 : 620)
    height: Math.min(520, Overlay.overlay ? Overlay.overlay.height - 32 : 520)

    function dataOrError(raw, message) {
        const result = JSON.parse(raw)
        if (result.success === true)
            return result.data
        errorText = message
        return null
    }

    function openForChapter(projectId, chapterId, chapterTitle) {
        if (!annotationBackendRef || !projectId || !chapterId) return
        sourceRef = { kind: "chapter", projectId: projectId, objectId: chapterId }
        title = qsTr("超链接：%1").arg(chapterTitle)
        errorText = ""
        links = []
        referenceTitles = []
        picking = false
        refresh()
        if (links.length === 0 && !errorText) startPicking()
        open()
    }

    function refresh() {
        const records = dataOrError(annotationBackendRef.list_links_for_source_json(
            JSON.stringify(sourceRef)), qsTr("无法读取章节链接"))
        if (!records) return
        links = records
        const refs = records.map(function(link) { return link.target.objectRef || null })
        const titles = refs.length ? JSON.parse(annotationBackendRef.annotation_reference_titles_json(
            JSON.stringify(refs))) : null
        referenceTitles = titles && titles.success ? titles.data : []
    }

    function startPicking() {
        errorText = ""
        picker.resetSearch()
        picking = true
    }

    function addLinks(targets) {
        errorText = ""
        const failed = []
        const source = JSON.stringify(sourceRef)
        let added = false
        for (const target of targets) {
            if (links.some(function(link) { return picker.sameTarget(link.target, target) })) continue
            if (dataOrError(annotationBackendRef.create_link_json(source, JSON.stringify(target)),
                            qsTr("部分链接未能添加，可以重试")) === null) {
                failed.push(target)
            } else {
                added = true
            }
        }
        refresh()
        if (added) linkRecordsChanged()
        picker.selectedTargets = failed
        picking = failed.length > 0
    }

    function removeLink(link) {
        errorText = ""
        if (dataOrError(annotationBackendRef.delete_link_json(sourceRef.projectId, link.linkId),
                        qsTr("无法删除链接")) === null) return
        refresh()
        linkRecordsChanged()
    }

    function followLink(link) {
        errorText = ""
        const result = dataOrError(annotationBackendRef.resolve_link_json(JSON.stringify(link.target)),
                                   qsTr("无法打开链接"))
        if (!result) return
        if (result.state === "exists" && result.target && result.target.objectRef) {
            navigating = true
            targetRequested(result.target)
        } else {
            errorText = result.state === "projectNotDownloaded"
                ? qsTr("目标作品尚未下载") : qsTr("链接目标不存在")
        }
    }

    ColumnLayout {
        anchors.fill: parent

        AnnotationLinkPicker {
            id: picker
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.picking
            objectName: "chapterLinkPicker"
            dt: root.dt
            starMapTargetsOnly: true
            searchBackendRef: root.searchBackendRef
            sourceRef: root.sourceRef
            projectId: sourceRef ? sourceRef.projectId : ""
            onCancelled: root.picking = false
            onTargetsSelected: function(targets) { root.addLinks(targets) }
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !root.picking
            clip: true

            ListView {
                id: list
                model: root.links
                delegate: RowLayout {
                    required property var modelData
                    required property int index
                    width: list.width
                    Button {
                        objectName: "openChapterLink-" + index
                        Layout.fillWidth: true
                        enabled: !root.navigating
                        text: modelData.label || root.referenceTitles[index]
                            || qsTr("未命名链接")
                        onClicked: root.followLink(modelData)
                    }
                    Button {
                        objectName: "removeChapterLink-" + index
                        icon.name: "edit-delete"
                        Accessible.name: qsTr("删除链接")
                        text: qsTr("移除")
                        enabled: !root.navigating
                        onClicked: root.removeLink(modelData)
                    }
                }
            }
        }

        Label {
            Layout.fillWidth: true
            text: root.errorText || qsTr("本章还没有链接")
            visible: root.errorText.length > 0 || (!root.picking && root.links.length === 0)
            color: root.errorText ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
            wrapMode: Text.Wrap
        }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            visible: !root.picking
            Button {
                text: qsTr("添加链接")
                enabled: !!root.searchBackendRef && !root.navigating
                onClicked: root.startPicking()
            }
            Button { text: qsTr("关闭"); enabled: !root.navigating; onClicked: root.close() }
        }
    }
}
