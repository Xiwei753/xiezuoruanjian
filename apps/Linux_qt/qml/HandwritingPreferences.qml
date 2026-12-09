pragma Singleton
import QtCore
import QtQuick
import Sujian 1.0

QtObject {
    id: root

    readonly property url fontUrl: prefs.fontUrl
    property alias dynamicInk: prefs.dynamicInk
    property alias durationMs: prefs.durationMs

    property string fontName: ""
    property bool fontImportFailed: false
    property int revision: 0
    property string handwritingSource: ""

    property ImportedWritingFont importedFont: ImportedWritingFont {}
    readonly property string selection: prefs.selection || (fontUrl.toString() ? "imported" : "default")
    readonly property string systemFamily: prefs.systemFamily
    readonly property var bundledSources: ({
        kai: Qt.resolvedUrl("fonts/LXGWWenKaiLite-Regular.ttf"),
        song: Qt.resolvedUrl("fonts/SourceHanSerifCN-Regular.otf"),
        sans: Qt.resolvedUrl("fonts/SourceHanSansCN-Regular.otf")
    })
    readonly property url bundledUrl: bundledSources[selection === "imported" ? "kai" : selection] || ""
    readonly property Loader bundledLoader: Loader {
        active: root.bundledUrl.toString() !== ""
        sourceComponent: FontLoader { source: root.bundledUrl }
    }
    readonly property string bundledFamily: bundledLoader.item
        && bundledLoader.item.status === FontLoader.Ready ? bundledLoader.item.name : "serif"
    readonly property string editorFontFamily: selection === "imported" && fontName !== ""
        ? fontName + ", " + bundledFamily
        : selection === "system" && systemFamily !== "" ? systemFamily : bundledFamily

    function displayName(key) {
        switch (key) {
        case "kai": return qsTr("楷体 · 霞鹜文楷")
        case "song": return qsTr("宋体 · 思源宋体")
        case "sans": return qsTr("黑体 · 思源黑体")
        case "system": return systemFamily || qsTr("系统字体")
        case "imported": return fontName || qsTr("已导入的手写字体")
        default: return qsTr("系统默认")
        }
    }

    function selectPreset(key, family = "") {
        if (key === "system") {
            if (!family)
                return
            prefs.systemFamily = family
        }
        prefs.selection = key
        if (fontName !== "")
            importedFont.select("")
        fontName = ""
        handwritingSource = ""
        fontImportFailed = false
    }

    function clearImportedFont() {
        if (selection === "imported")
            selectPreset("default")
        prefs.fontUrl = ""
        fontImportFailed = false
    }

    function selectFont(source) {
        const url = source.toString()
        if (url === "") {
            clearImportedFont()
            return true
        }
        const name = importedFont.select(url)
        fontImportFailed = name === ""
        if (fontImportFailed)
            return false
        prefs.fontUrl = source
        fontName = name
        prefs.selection = "imported"
        revision += 1
        // Invalidate the editor's cached SJHW table once per successful selection.
        // QUrl.toLocalFile() strips the revision fragment.
        handwritingSource = name !== "" ? url + "#sujian-font-" + revision : ""
        return true
    }

    Component.onCompleted: {
        if (selection === "imported" && prefs.fontUrl.toString() !== "")
            selectFont(prefs.fontUrl)
    }

    property Settings storage: Settings {
        id: prefs
        location: "file:" + StandardPaths.writableLocation(StandardPaths.AppConfigLocation) + "/handwriting.ini"
        category: "Handwriting"
        property url fontUrl: ""
        property string selection: ""
        property string systemFamily: ""
        property bool dynamicInk: false
        property int durationMs: 190
    }
}
