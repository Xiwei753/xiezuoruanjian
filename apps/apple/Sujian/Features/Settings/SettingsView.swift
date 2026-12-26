import Foundation
import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    if app.settings == nil {
                        ErrorBanner(message: "无法读取本地设置，请关闭设置页后重试。")
                    }
                    appearanceSection
                    editorSection
                    diagnosticsSection
                    handdrawnSection
                    aboutSection
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 16)
            }
            .background(theme.palette.background.ignoresSafeArea())
            .navigationTitle("设置")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("完成") {
                        Task { @MainActor in
                            await app.flushSettings()
                            dismiss()
                        }
                    }
                    .disabled(app.settings == nil)
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 520, idealWidth: 600, minHeight: 560, idealHeight: 700)
        #endif
    }

    // MARK: - 外观

    private var appearanceSection: some View {
        SettingsSection(title: "外观") {
            VStack(alignment: .leading, spacing: 8) {
                Text("外观模式")
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                Picker("外观模式", selection: appearanceModeBinding) {
                    Text("跟随系统").tag("system")
                    Text("浅色").tag("light")
                    Text("深色").tag("dark")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }

            if !app.themes.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Text("内置主题")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                    Picker("内置主题", selection: themeIdBinding) {
                        ForEach(app.themes, id: \.themeId) { item in
                            Text(item.name).tag(item.themeId)
                        }
                    }
                    .pickerStyle(.menu)
                    .labelsHidden()
                    Text("当前主题：\(theme.themeName)")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.outline)
                }
            }
            Text("跟随系统会随当前系统浅色/深色外观切换同一主题的明暗色板。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.outline)
        }
    }

    // MARK: - 编辑器

    private var editorSection: some View {
        SettingsSection(title: "编辑器") {
            sliderRow(
                title: "字号",
                valueText: String(format: "%.0f", app.settings?.editorFontSize ?? 16),
                binding: fontSizeBinding,
                range: app.ranges?.fontSize,
                fallbackMin: 12,
                fallbackMax: 32,
                fallbackStep: 1
            )
            sliderRow(
                title: "行距",
                valueText: String(format: "%.1f 倍", app.settings?.editorLineSpacingMultiplier ?? 1.5),
                binding: lineSpacingBinding,
                range: app.ranges?.lineSpacing,
                fallbackMin: 1.2,
                fallbackMax: 2.4,
                fallbackStep: 0.05
            )
            Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
            Toggle("自动保存", isOn: autoSaveEnabledBinding)
                .tint(theme.palette.primary)
            if app.settings?.autoSaveEnabled ?? true {
                sliderRow(
                    title: "自动保存延迟",
                    valueText: String(format: "%.1f 秒", Double(app.settings?.autoSaveDelayMs ?? 1500) / 1000.0),
                    binding: autoSaveDelayBinding,
                    range: app.ranges?.autoSaveDelayMs,
                    fallbackMin: 1000,
                    fallbackMax: 15000,
                    fallbackStep: 500
                )
            }
            Text("编辑器在退出页面、切到后台时会立即保存未提交的正文改动。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.outline)
        }
    }

    // MARK: - 诊断

    private var diagnosticsSection: some View {
        SettingsSection(title: "诊断") {
            Toggle("启用诊断日志", isOn: diagnosticsEnabledBinding)
                .tint(theme.palette.primary)
            Toggle("记录详细诊断事件", isOn: diagnosticsVerboseBinding)
                .tint(theme.palette.primary)
                .disabled(!(app.settings?.diagnosticsEnabled ?? true))
            Text("诊断日志由 Rust Core 统一脱敏并写入应用私有日志目录，不记录正文。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.outline)
        }
    }

    // MARK: - 手绘主题

    private var handdrawnSection: some View {
        SettingsSection(title: "手绘主题") {
            HanddrawnThemeSettingsView()
        }
    }

    // MARK: - 关于

    private var aboutSection: some View {
        SettingsSection(title: "关于") {
            HStack {
                Text("素笺写作")
                    .font(.system(size: 15, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onSurface)
                Spacer()
                Text(AppleDevice.appVersion)
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            Text("共享 Rust Core 的数据格式、作品/卷章结构与同步协议；客户端只负责平台界面与系统能力。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.outline)
            Text("设备 ID：\(AppleDevice.loadOrCreateDeviceId())")
                .font(.system(size: 11))
                .foregroundStyle(theme.palette.outline)
                .textSelection(.enabled)
        }
    }

    // MARK: - 绑定

    private var appearanceModeBinding: Binding<String> {
        Binding(
            get: { app.settings?.appearanceMode ?? "system" },
            set: { newValue in
                app.updateSettings { $0.appearanceMode = newValue }
            }
        )
    }

    private var themeIdBinding: Binding<String> {
        Binding(
            get: {
                let selected = app.settings?.selectedBuiltinThemeId ?? ""
                if !selected.isEmpty { return selected }
                return app.themes.first?.themeId ?? ""
            },
            set: { newValue in
                app.updateSettings { $0.selectedBuiltinThemeId = newValue }
            }
        )
    }

    private var fontSizeBinding: Binding<Double> {
        Binding(
            get: { Double(app.settings?.editorFontSize ?? 16) },
            set: { newValue in
                app.updateSettings { $0.editorFontSize = Float(newValue) }
            }
        )
    }

    private var lineSpacingBinding: Binding<Double> {
        Binding(
            get: { Double(app.settings?.editorLineSpacingMultiplier ?? 1.5) },
            set: { newValue in
                app.updateSettings { $0.editorLineSpacingMultiplier = Float(newValue) }
            }
        )
    }

    private var autoSaveEnabledBinding: Binding<Bool> {
        Binding(
            get: { app.settings?.autoSaveEnabled ?? true },
            set: { newValue in
                app.updateSettings { $0.autoSaveEnabled = newValue }
            }
        )
    }

    private var autoSaveDelayBinding: Binding<Double> {
        Binding(
            get: { Double(app.settings?.autoSaveDelayMs ?? 1500) },
            set: { newValue in
                app.updateSettings { $0.autoSaveDelayMs = UInt64(max(0, newValue)) }
            }
        )
    }

    private var diagnosticsEnabledBinding: Binding<Bool> {
        Binding(
            get: { app.settings?.diagnosticsEnabled ?? true },
            set: { newValue in
                app.updateSettings { $0.diagnosticsEnabled = newValue }
            }
        )
    }

    private var diagnosticsVerboseBinding: Binding<Bool> {
        Binding(
            get: { app.settings?.diagnosticsVerbose ?? true },
            set: { newValue in
                app.updateSettings { $0.diagnosticsVerbose = newValue }
            }
        )
    }

    private func sliderRow(
        title: String,
        valueText: String,
        binding: Binding<Double>,
        range: SettingsRangeDto?,
        fallbackMin: Double,
        fallbackMax: Double,
        fallbackStep: Double
    ) -> some View {
        let lower = range?.min ?? fallbackMin
        let upper = range?.max ?? fallbackMax
        let step = max(range?.step ?? fallbackStep, 0.0001)
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title)
                    .font(.system(size: 14))
                    .foregroundStyle(theme.palette.onSurface)
                Spacer()
                Text(valueText)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .monospacedDigit()
            }
            Slider(value: binding, in: lower...upper, step: step)
                .tint(theme.palette.primary)
        }
    }
}

private struct SettingsSection<Content: View>: View {
    @Environment(\.appTheme) private var theme
    let title: String
    let content: Content

    init(title: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            VStack(alignment: .leading, spacing: 12) {
                content
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .cardSurface(theme)
        }
    }
}
