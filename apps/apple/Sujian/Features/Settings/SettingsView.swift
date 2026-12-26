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
                    ForEach(SettingsCategory.allCases) { category in
                        SettingsSection(title: category.title) {
                            SettingsCategoryContent(category: category)
                        }
                    }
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
}
