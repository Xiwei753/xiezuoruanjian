import SwiftUI

enum EditorPresentation {
    case compact
    case wide
}

struct EditorView: View {
    @EnvironmentObject private var app: AppModel
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    @Environment(\.appTheme) private var theme
    @Environment(\.scenePhase) private var scenePhase

    let ref: ChapterRef
    var presentation: EditorPresentation = .compact

    @StateObject private var model = EditorModel()

    private var fontSize: CGFloat {
        CGFloat(app.settings?.editorFontSize ?? 16)
    }

    private var lineSpacing: CGFloat {
        let multiplier = CGFloat(app.settings?.editorLineSpacingMultiplier ?? 1.5)
        return max(0, fontSize * (multiplier - 1))
    }

    private var horizontalPadding: CGFloat {
        presentation == .wide ? DesignTokens.pagePaddingWide : DesignTokens.pagePaddingCompact
    }

    private var textHorizontalPadding: CGFloat {
        presentation == .wide ? 28 : 8
    }

    var body: some View {
        VStack(spacing: 0) {
            if presentation == .wide {
                wideHeader
            }
            if let errorMessage = model.errorMessage {
                ErrorBanner(
                    message: errorMessage,
                    retryTitle: model.loadFailed ? "重试" : nil,
                    onRetry: model.loadFailed ? { Task { await model.retryOpen() } } : nil
                )
                .padding(.horizontal, horizontalPadding)
                .padding(.top, 10)
            }
            ZStack(alignment: .topLeading) {
                TextEditor(text: $model.text)
                    .font(.system(size: fontSize))
                    .lineSpacing(lineSpacing)
                    .foregroundStyle(theme.palette.onSurface)
                    .scrollContentBackground(.hidden)
                    .padding(.horizontal, textHorizontalPadding)
                    .padding(.vertical, 12)
                    .disabled(model.isLoading || model.loadFailed)
                    .onChange(of: model.text) { _, _ in
                        model.textDidChange(
                            autosaveEnabled: app.settings?.autoSaveEnabled ?? true,
                            delayMs: app.settings?.autoSaveDelayMs ?? 1500
                        )
                    }
                if model.text.isEmpty && !model.isLoading && !model.loadFailed {
                    Text("开始写作…")
                        .font(.system(size: fontSize))
                        .foregroundStyle(theme.palette.onSurfaceVariant.opacity(0.65))
                        .padding(.horizontal, textHorizontalPadding + 5)
                        .padding(.vertical, 20)
                        .allowsHitTesting(false)
                }
                if model.isLoading {
                    ProgressView()
                        .controlSize(.regular)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(theme.palette.background.opacity(0.72))
                }
            }
            if presentation == .compact {
                compactStatusBar
            }
        }
        .background(theme.palette.background.ignoresSafeArea())
        .navigationTitle(presentation == .compact ? ref.chapterTitle : "")
        .toolbar {
            if presentation == .compact {
                ToolbarItem(placement: .primaryAction) {
                    saveButton
                }
            }
        }
        .task(id: ref.id) {
            guard let core = app.core else { return }
            await model.open(core: core, ref: ref)
        }
        .onDisappear {
            Task { await model.saveOnExit() }
        }
        .onChange(of: scenePhase) { _, newPhase in
            if newPhase != .active {
                Task { await model.save(manual: true) }
            }
        }
    }

    private var saveButton: some View {
        Button {
            Task { await model.save(manual: true) }
        } label: {
            if model.isSaving {
                ProgressView()
                    .controlSize(.small)
            } else {
                Text("保存")
            }
        }
        .buttonStyle(.borderedProminent)
        .tint(theme.palette.primary)
        .disabled(model.isSaving || !model.hasUnsavedChanges || model.loadFailed)
    }

    private var compactStatusBar: some View {
        HStack(spacing: 12) {
            Text("已保存字数 \(DisplayFormatters.compactNumber(model.wordCount))")
            Text("当前字符 \(model.characterCount)")
            Spacer()
            Text(model.statusText)
        }
        .font(.system(size: 12))
        .foregroundStyle(theme.palette.onSurfaceVariant)
        .padding(.horizontal, DesignTokens.pagePaddingCompact)
        .padding(.vertical, 9)
        .background(theme.palette.surfaceContainerLow)
        .overlay(alignment: .top) {
            Rectangle().fill(theme.palette.outlineVariant.opacity(0.35)).frame(height: 1)
        }
    }

    private var wideHeader: some View {
        HStack(alignment: .center, spacing: 16) {
            VStack(alignment: .leading, spacing: 4) {
                Text(ref.chapterTitle)
                    .font(.system(size: 24, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                    .lineLimit(1)
                Text("\(ref.projectTitle) · \(ref.volumeTitle)")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .lineLimit(1)
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 2) {
                Text("已保存 \(DisplayFormatters.compactNumber(model.wordCount)) 字 · 当前 \(model.characterCount) 字符")
                    .font(.system(size: 12))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                Text(model.statusText)
                    .font(.system(size: 12))
                    .foregroundStyle(model.statusText.contains("失败") ? theme.palette.error : theme.palette.onSurfaceVariant)
            }
            saveButton
        }
        .padding(.horizontal, DesignTokens.pagePaddingWide)
        .padding(.vertical, 16)
        .background(theme.palette.surface)
        .overlay(alignment: .bottom) {
            Rectangle().fill(theme.palette.outlineVariant.opacity(0.35)).frame(height: 1)
        }
    }
}
