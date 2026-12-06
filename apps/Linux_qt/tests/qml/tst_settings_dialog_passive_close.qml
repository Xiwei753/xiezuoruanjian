import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 600
    QtObject {
        id: backend
        property bool setting_auto_save_enabled: true
        property bool setting_typing_animation_enabled: false
        property bool setting_smooth_cursor_enabled: true
        property bool setting_coordinated_text_cursor_animation_enabled: false
        property bool ai_enabled: false
        property bool ai_available: true
        property int setting_auto_save_delay_ms: 1750
        property real setting_font_size: 16.4
        property real setting_line_spacing: 1.55
        property bool setting_auto_indent_enabled: true
        property real setting_auto_indent_width: 0
        property int setting_typing_animation_duration_ms: 105
        property int setting_smooth_cursor_duration_ms: 85
        property int flushCount: 0
        property int pendingCount: 0
        function list_builtin_themes_json() { return "[]" }
        function debounced_save_local_settings() { pendingCount += 1 }
        function flush_pending_settings_save() { flushCount += 1; return true }
    }

    Sujian.KdeSettingsPage {
        id: settings
        anchors.fill: parent
        settingsBackendRef: backend
    }

    SignalSpy {
        id: changedSpy
        target: settings
        signalName: "settingsChanged"
    }

    TestCase {
        name: "SettingsDialogPassiveClose"
        when: windowShown

        function init() {
            settings.settingsDirty = false
            backend.setting_auto_indent_width = 0
            backend.setting_auto_save_delay_ms = 1750
            backend.setting_font_size = 16.4
            backend.setting_line_spacing = 1.55
            backend.flushCount = 0
            backend.pendingCount = 0
            changedSpy.clear()
            settings.onDialogOpened()
        }

        function findSetting(item, label) {
            if (item.label === label) return item
            for (const child of item.children) {
                const match = findSetting(child, label)
                if (match) return match
            }
            return null
        }

        function test_passive_close_does_not_round_or_save_values() {
            settings.onDialogClosed()
            compare(backend.setting_auto_indent_width, 0)
            compare(backend.setting_font_size, 16.4)
            compare(backend.setting_auto_save_delay_ms, 1750)
            compare(backend.setting_line_spacing, 1.55)
            compare(backend.flushCount, 0)
            compare(changedSpy.count, 0)
        }

        function test_zero_indent_uses_the_actual_value() {
            const indent = findSetting(settings, "首行缩进宽度")
            verify(indent !== null)
            compare(indent.value, 0)
        }

        function test_user_edit_flushes_without_overwriting_other_backend_updates() {
            const font = findSetting(settings, "字体大小")
            verify(font !== null)
            font.clicked()
            keyClick(Qt.Key_Up)
            compare(backend.setting_font_size, 17)
            compare(backend.pendingCount, 1)
            backend.setting_line_spacing = 1.9
            settings.onDialogClosed()
            compare(backend.setting_font_size, 17)
            compare(backend.setting_line_spacing, 1.9)
            compare(backend.flushCount, 1)
            compare(changedSpy.count, 1)
        }
    }
}
