import SwiftUI

enum EditorPresentation {
    case compact
    case wide
}

/// 窄屏包装：自己持有编辑会话模型。
struct EditorView: View {
    let ref: ChapterRef
    var presentation: EditorPresentation = .compact

    @StateObject private var model = EditorModel()

    var body: some View {
        EditorSurface(ref: ref, presentation: presentation, model: model)
    }
}

/// 编辑器表面：窄屏与宽屏共用同一套正文/保存实现；宽屏由写作工作台注入模型与顶栏。
struct EditorSurface: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @Environment(\.scenePhase) private var scenePhase

    let ref: ChapterRef
    let presentation: EditorPresentation
    @ObservedObject var model: EditorModel

    private var fontSize: CGFloat {
        CGFloat(app.settings?.editorFontSize ?? 16)
    }

    private var lineSpacing: CGFloat {
        let multiplier = CGFloat(app.settings?.editorLineSpacingMultiplier ?? 1.5)
        return max(0, fontSize * (multiplier - 1))
    }

    private var horizontalPadding: CGFloat {
        presentation == .wide ? 24 : DesignTokens.pagePaddingCompact
    }

    private var textHorizontalPadding: CGFloat {
        presentation == .wide ? 28 : 8
    }

    var body: some View {
        VStack(spacing: 0) {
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

            if presentation == .wide {
                wideStatusBar
            } else {
                compactStatusBar
            }
        }
        .background {
            if presentation == .compact {
                theme.palette.background.ignoresSafeArea()
            } else {
                Color.clear
            }
        }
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
                Task { await model.save(manual: false) }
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

    /// 宽屏正文列底部状态条，只属于正文列，不承担页面导航。
    private var wideStatusBar: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(height: 1)
            HStack(spacing: 12) {
                Text("已保存字数 \(DisplayFormatters.compactNumber(model.wordCount)) 字")
                Spacer(minLength: 8)
                Text("当前 \(model.characterCount) 字符")
                Spacer(minLength: 8)
                Text(model.statusText)
                    .foregroundStyle(
                        model.statusText.contains("失败") ? theme.palette.error : theme.palette.onSurfaceVariant
                    )
            }
            .font(.system(size: 12))
            .foregroundStyle(theme.palette.onSurfaceVariant)
            .padding(.horizontal, 16)
            .frame(height: 28)
        }
        .background(theme.palette.surfaceContainerLowest)
    }
}
