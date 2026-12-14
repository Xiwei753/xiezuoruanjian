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
        property bool flushSucceeds: true
        property int immediateSaveCount: 0
        property int pendingCount: 0
        property int exportedCount: 0
        function export_diagnostics_pack() {
            exportedCount += 1
            return JSON.stringify({
                success: true,
                nativeZipPath: "/tmp/<b>合成 & 路径/诊断.zip",
                nativeExportDir: "/tmp/<b>合成 & 路径",
                openedExportDir: true
            })
        }
        function list_builtin_themes_json() { return "[]" }
        function settings_ranges_json() {
            return JSON.stringify({
                fontSize: { min: 12, max: 72, step: 1 },
                lineSpacing: { min: 1, max: 3, step: 0.1 },
                autoIndentWidth: { min: 0, max: 8, step: 0.5 },
                animationDurationMs: { min: 30, max: 1000, step: 10 },
                autoSaveDelayMs: { min: 1000, max: 10000, step: 1000 }
            })
        }
        function debounced_save_local_settings() { pendingCount += 1 }
        function save_local_settings() { immediateSaveCount += 1; return flushSucceeds }
        function flush_pending_settings_save() { flushCount += 1; return flushSucceeds }
    }

    Sujian.KdeSettingsPage {
        id: settings
        anchors.fill: parent
        settingsBackendRef: backend
    }

    Sujian.SettingsDialog {
        id: settingsDialog
        settingsBackendRef: backend
        onSwitchWorkspaceRequested: close()
    }

    SignalSpy {
        id: switchSpy
        target: settingsDialog
        signalName: "switchWorkspaceRequested"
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
            backend.immediateSaveCount = 0
            backend.flushSucceeds = true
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

        function findText(item, predicate) {
            if (typeof item.text === "string" && predicate(item.text)) return item
            for (const child of item.children) {
                const match = findText(child, predicate)
                if (match) return match
            }
            return null
        }

        function test_export_shows_literal_path_even_if_it_looks_like_markup() {
            const button = findText(settings, text => text === "导出日志")
            verify(button !== null)
            button.clicked()
            compare(backend.exportedCount, 1)
            const feedback = findText(settings, text => text.startsWith("日志 zip: "))
            verify(feedback !== null)
            verify(feedback.text.includes("/tmp/<b>合成 & 路径/诊断.zip"))
            compare(feedback.textFormat, Text.PlainText)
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

        function test_failed_write_remains_pending_and_retries() {
            const font = findSetting(settings, "字体大小")
            verify(font !== null)
            font.clicked()
            keyClick(Qt.Key_Up)
            compare(backend.setting_font_size, 17)
            backend.flushSucceeds = false
            settings.onDialogClosed()
            compare(backend.flushCount, 1)
            verify(settings.settingsDirty)
            compare(changedSpy.count, 0)

            backend.flushSucceeds = true
            settings.onDialogOpened()
            settings.onDialogClosed()
            compare(backend.flushCount, 2)
            compare(backend.setting_font_size, 17)
            verify(!settings.settingsDirty)
            compare(changedSpy.count, 1)
        }

        function test_failed_immediate_write_is_scheduled_for_retry() {
            settings.settingsDirty = true
            backend.flushSucceeds = false
            settings.saveAndNotify()
            compare(backend.immediateSaveCount, 1)
            compare(backend.pendingCount, 1)
            verify(settings.settingsDirty)
            compare(changedSpy.count, 0)

            backend.flushSucceeds = true
            settings.onDialogClosed()
            compare(backend.flushCount, 1)
            verify(!settings.settingsDirty)
            compare(changedSpy.count, 1)
        }

        function test_units_round_trip_in_editable_settings() {
            const locale = Qt.locale("zh_CN")
            for (const [label, value] of [
                ["字体大小", 17],
                ["打字动画持续时间", 105],
                ["平滑光标持续时间", 85],
                ["自动保存延迟", 3]
            ]) {
                const field = findSetting(settings, label)
                verify(field !== null, label)
                compare(field.valueFromText(field.textFromValue(value, locale), locale), value, label)
                compare(field.valueFromText(String(value), locale), value, label)
            }
        }

        function test_workspace_switch_waits_for_pending_settings() {
            switchSpy.clear()
            settingsDialog.open()
            tryVerify(() => settingsDialog.opened)
            const font = findSetting(settingsDialog.contentItem, "字体大小")
            verify(font !== null)
            compare(backend.setting_font_size, 16.4)
            compare(font.value, 16)
            compare(backend.pendingCount, 0)
            font.clicked()
            keyClick(Qt.Key_Up)
            compare(backend.setting_font_size, 17)
            backend.flushSucceeds = false
            settingsDialog.requestWorkspaceSwitch()
            compare(switchSpy.count, 0)
            verify(settingsDialog.opened)
            verify(settingsDialog.workspaceSwitchError.length > 0)

            backend.flushSucceeds = true
            settingsDialog.requestWorkspaceSwitch()
            compare(switchSpy.count, 1)
            tryVerify(() => !settingsDialog.visible)
            compare(settingsDialog.workspaceSwitchError, "")
            compare(backend.setting_font_size, 17)
            compare(backend.flushCount, 2)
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
