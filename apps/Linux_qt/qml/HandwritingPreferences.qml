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
    property Settings storage: Settings {
        id: prefs
        location: "file:" + StandardPaths.writableLocation(StandardPaths.AppConfigLocation) + "/handwriting.ini"
        category: "Handwriting"
        property url fontUrl: ""
        property bool dynamicInk: false
        property int durationMs: 190
    }
}
