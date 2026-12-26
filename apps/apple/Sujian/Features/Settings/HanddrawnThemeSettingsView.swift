import Foundation
import SwiftUI
import UniformTypeIdentifiers

struct HanddrawnThemeSettingsView: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel

    @State private var selectedResourceId = ""
    @State private var previewFrame: HanddrawnFrame?
    @State private var showImporter = false
    @State private var busy = false
    @State private var playing = false
    @State private var playbackToken = UUID()
    @State private var failureMessage: String?

    private var selectedResource: HanddrawnResource? {
        handdrawn.state.resources.first(where: { $0.id == selectedResourceId })
    }

    private var hasPackage: Bool {
        handdrawn.state.name != nil
    }

    private var errorText: String? {
        failureMessage ?? handdrawn.lastError
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .center, spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(handdrawn.state.name ?? "未导入手绘资源")
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(2)
                    Text("资源包 ( .sjart ) 仅保存在当前设备")
                        .font(.system(size: 11))
                        .foregroundStyle(theme.palette.outline)
                }
                Spacer()
                Button(hasPackage ? "替换资源" : "导入资源") {
                    failureMessage = nil
                    showImporter = true
                }
                .buttonStyle(.bordered)
                .tint(theme.palette.primary)
                .disabled(busy)
            }

            if let errorText, !errorText.isEmpty {
                Text(errorText)
                    .font(.system(size: 12))
                    .foregroundStyle(theme.palette.error)
            }

            if hasPackage {
                Toggle("使用手绘资源", isOn: Binding(
                    get: { handdrawn.state.enabled },
                    set: { newValue in
                        failureMessage = nil
                        Task { @MainActor in
                            busy = true
                            await handdrawn.setEnabled(newValue)
                            busy = false
                        }
                    }
                ))
                .tint(theme.palette.primary)
                .disabled(busy)

                Toggle("手绘图标动画", isOn: Binding(
                    get: { handdrawn.state.animationsEnabled },
                    set: { newValue in
                        failureMessage = nil
                        Task { @MainActor in
                            busy = true
                            await handdrawn.setAnimationsEnabled(newValue)
                            busy = false
                        }
                    }
                ))
                .tint(theme.palette.primary)
                .disabled(busy)

                if !handdrawn.state.resources.isEmpty {
                    Picker("预览资源", selection: $selectedResourceId) {
                        ForEach(handdrawn.state.resources) { resource in
                            Text(resource.id).tag(resource.id)
                        }
                    }
                    .pickerStyle(.menu)
                    .onChange(of: selectedResourceId) { _, _ in
                        playing = false
                        refreshPreview()
                    }

                    HStack(spacing: 16) {
                        ZStack {
                            RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                                .fill(theme.palette.surfaceContainerLowest)
                            if selectedResourceId.isEmpty {
                                Text("选择资源预览")
                                    .font(.system(size: 12))
                                    .foregroundStyle(theme.palette.outline)
                            } else if let frame = previewFrame {
                                HanddrawnLiveIconView(
                                    resourceId: selectedResourceId,
                                    restFrame: frame,
                                    animate: playing,
                                    iconSize: 72,
                                    preview: true
                                )
                                .id("\(selectedResourceId)-\(playbackToken.uuidString)")
                            } else {
                                ProgressView()
                            }
                        }
                        .frame(width: 120, height: 120)
                        .overlay(
                            RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                                .stroke(theme.palette.outlineVariant.opacity(0.4), lineWidth: 1)
                        )

                        VStack(alignment: .leading, spacing: 8) {
                            if let resource = selectedResource {
                                Text(resource.id)
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundStyle(theme.palette.onSurface)
                                Text(resource.kind + (resource.animated ? " · 动画" : " · 静态"))
                                    .font(.system(size: 11))
                                    .foregroundStyle(theme.palette.outline)
                            }
                            Button("播放动画") {
                                playing = false
                                playbackToken = UUID()
                                playing = true
                            }
                            .buttonStyle(.bordered)
                            .tint(theme.palette.primary)
                            .disabled(previewFrame == nil || (previewFrame?.durationMs ?? 0) <= 0)
                            Text("预览不受“使用手绘资源”开关影响。")
                                .font(.system(size: 11))
                                .foregroundStyle(theme.palette.outline)
                        }
                        Spacer(minLength: 0)
                    }
                }

                Divider().overlay(theme.palette.outlineVariant.opacity(0.35))

                Button("重置手绘资源", role: .destructive) {
                    failureMessage = nil
                    playing = false
                    Task { @MainActor in
                        busy = true
                        await handdrawn.reset()
                        busy = false
                        selectedResourceId = ""
                        previewFrame = nil
                    }
                }
                .buttonStyle(.bordered)
                .tint(theme.palette.error)
                .disabled(busy)
            } else {
                Text("没有手绘资源时，界面图标使用系统 SF Symbols。")
                    .font(.system(size: 12))
                    .foregroundStyle(theme.palette.outline)
            }
        }
        .fileImporter(
            isPresented: $showImporter,
            allowedContentTypes: [.data],
            allowsMultipleSelection: false
        ) { result in
            handleImport(result)
        }
        .task {
            refreshSelection()
            refreshPreview()
        }
        .onChange(of: handdrawn.state) { _, _ in
            refreshSelection()
            refreshPreview()
        }
    }

    private func handleImport(_ result: Result<[URL], Error>) {
        failureMessage = nil
        switch result {
        case .success(let urls):
            guard let url = urls.first else { return }
            Task { @MainActor in
                busy = true
                await handdrawn.importPackage(from: url)
                busy = false
                failureMessage = handdrawn.lastError
                refreshSelection()
                refreshPreview()
            }
        case .failure(let error):
            failureMessage = (error as? LocalizedError)?.errorDescription ?? "无法读取所选文件"
        }
    }

    private func refreshSelection() {
        let resources = handdrawn.state.resources
        if resources.isEmpty {
            selectedResourceId = ""
            return
        }
        if !resources.contains(where: { $0.id == selectedResourceId }) {
            selectedResourceId = resources.first?.id ?? ""
        }
        playing = false
    }

    private func refreshPreview() {
        let id = selectedResourceId
        guard !id.isEmpty else {
            previewFrame = nil
            return
        }
        Task { @MainActor in
            let frame = await handdrawn.frame(id: id, timeMs: -1, preview: true)
            guard selectedResourceId == id else { return }
            previewFrame = frame
        }
    }
}
