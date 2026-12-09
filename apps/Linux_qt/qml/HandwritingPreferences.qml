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
    readonly property Loader fallbackLoader: Loader {
        active: root.fontName !== ""
        sourceComponent: FontLoader { source: Qt.resolvedUrl("fonts/LXGWWenKaiLite-Regular.ttf") }
    }
    readonly property string fallbackFamily: fallbackLoader.item
            && fallbackLoader.item.status === FontLoader.Ready ? fallbackLoader.item.name : "serif"
    readonly property string editorFontFamily: fontName !== ""
            ? fontName + ", " + fallbackFamily : "serif"

    function selectFont(source) {
        const url = source.toString()
        const name = importedFont.select(url)
        fontImportFailed = url !== "" && name === ""
        if (fontImportFailed)
            return false
        prefs.fontUrl = source
        fontName = name
        revision += 1
        // Invalidate the editor's cached SJHW table once per successful selection.
        // QUrl.toLocalFile() strips the revision fragment.
        handwritingSource = name !== "" ? url + "#sujian-font-" + revision : ""
        return true
    }

    Component.onCompleted: {
        if (prefs.fontUrl.toString() !== "")
            selectFont(prefs.fontUrl)
    }

    property Settings storage: Settings {
        id: prefs
        location: "file:" + StandardPaths.writableLocation(StandardPaths.AppConfigLocation) + "/handwriting.ini"
        category: "Handwriting"
        property url fontUrl: ""
        property bool dynamicInk: false
        property int durationMs: 190
    }
}
