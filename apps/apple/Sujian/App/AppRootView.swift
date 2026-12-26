import SwiftUI

struct AppRootView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.colorScheme) private var systemColorScheme
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        let theme = app.resolveTheme(systemScheme: systemColorScheme)
        Group {
            switch app.phase {
            case .loading:
                LaunchLoadingView()
            case .failed(let message):
                LaunchErrorView(message: message) {
                    app.retry()
                }
            case .ready:
                RootLayoutView()
            }
        }
        .environment(\.appTheme, theme)
        .environmentObject(HanddrawnThemeModel.shared)
        .preferredColorScheme(app.preferredColorScheme)
        .tint(theme.palette.primary)
        .task {
            await app.bootstrap()
        }
        .onChange(of: scenePhase) { _, newPhase in
            if newPhase == .background || newPhase == .inactive {
                Task { await app.flushSettings() }
            }
        }
    }
}

private struct RootLayoutView: View {
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    #endif

    var body: some View {
        Group {
            #if os(iOS)
            if horizontalSizeClass == .regular {
                WideRootView()
            } else {
                CompactRootView()
            }
            #else
            WideRootView()
            #endif
        }
    }
}

private struct LaunchLoadingView: View {
    @Environment(\.appTheme) private var theme

    var body: some View {
        ZStack {
            theme.palette.background.ignoresSafeArea()
            VStack(spacing: 16) {
                Image(systemName: "book.closed.fill")
                    .font(.system(size: 44, weight: .regular))
                    .foregroundStyle(theme.palette.primary)
                Text("素笺写作")
                    .font(.system(size: 26, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                ProgressView()
                    .tint(theme.palette.primary)
                Text("正在打开作品库…")
                    .font(.footnote)
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
        }
    }
}

private struct LaunchErrorView: View {
    @Environment(\.appTheme) private var theme
    let message: String
    let onRetry: () -> Void

    var body: some View {
        ZStack {
            theme.palette.background.ignoresSafeArea()
            VStack(spacing: 16) {
                Image(systemName: "exclamationmark.triangle")
                    .font(.system(size: 36))
                    .foregroundStyle(theme.palette.error)
                Text("无法打开作品库")
                    .font(.system(size: 22, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                Text(message)
                    .font(.callout)
                    .multilineTextAlignment(.center)
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .textSelection(.enabled)
                    .frame(maxWidth: 460)
                Button("重试", action: onRetry)
                    .buttonStyle(.borderedProminent)
                    .tint(theme.palette.primary)
                    .frame(maxWidth: 160)
            }
            .padding(24)
        }
    }
}
