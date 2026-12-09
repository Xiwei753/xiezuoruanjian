pragma Singleton
import QtCore
import QtQuick

QtObject {
    property alias fontUrl: prefs.fontUrl
    property alias dynamicInk: prefs.dynamicInk
    property alias durationMs: prefs.durationMs
    readonly property FontLoader face: FontLoader {
        source: prefs.fontUrl
    }
    readonly property Loader fallbackLoader: Loader {
        active: face.status === FontLoader.Ready
        sourceComponent: FontLoader { source: Qt.resolvedUrl("fonts/LXGWWenKaiLite-Regular.ttf") }
    }
    readonly property string fallbackFamily: fallbackLoader.item
            && fallbackLoader.item.status === FontLoader.Ready ? fallbackLoader.item.name : "serif"
    // The native editor constructs QFont from a comma-separated family list.
    // Keep the existing serif default when no local face is selected.
    readonly property string editorFontFamily: face.status === FontLoader.Ready
            ? face.name + ", " + fallbackFamily
            : "serif"
    property Settings storage: Settings {
        id: prefs
        location: "file:" + StandardPaths.writableLocation(StandardPaths.AppConfigLocation) + "/handwriting.ini"
        category: "Handwriting"
        property url fontUrl: ""
        property bool dynamicInk: false
        property int durationMs: 190
    }
}
