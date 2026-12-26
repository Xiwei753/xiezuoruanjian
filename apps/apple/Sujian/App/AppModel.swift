import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    enum Phase: Equatable {
        case loading
        case ready
        case failed(String)
    }

    @Published private(set) var phase: Phase = .loading
    @Published var settings: LocalSettingsDto?
    @Published private(set) var ranges: LocalSettingsRangesDto?
    @Published private(set) var themes: [BuiltinThemeDto] = []

    private(set) var core: WriterCoreService?
    private let networkMonitor = NetworkMonitor()
    private var networkStarted = false
    private var bootstrapping = false

    private var settingsSaveTask: Task<Void, Never>?
    private var settingsSaveGeneration = 0

    var preferredColorScheme: ColorScheme? {
        guard let mode = settings?.appearanceMode else { return nil }
        switch mode {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    func resolveTheme(systemScheme: ColorScheme) -> AppTheme {
        ThemeResolver.resolve(settings: settings, themes: themes, systemScheme: systemScheme)
    }

    func bootstrap() async {
        if bootstrapping || phase == .ready {
            return
        }
        bootstrapping = true
        defer { bootstrapping = false }
        phase = .loading
        startNetworkMonitorIfNeeded()
        do {
            let service = WriterCoreService()
            let snapshot = try await service.open()
            core = service
            settings = snapshot.settings
            ranges = snapshot.ranges
            themes = snapshot.themes
            await HanddrawnThemeModel.shared.initialize(root: snapshot.paths.appDataRoot)
            await service.updateNetworkState(networkMonitor.currentSnapshot)
            phase = .ready
        } catch {
            let message: String
            if let localized = error as? LocalizedError, let description = localized.errorDescription {
                message = description
            } else {
                message = String(describing: error)
            }
            phase = .failed(message)
        }
    }

    func retry() {
        if bootstrapping {
            return
        }
        Task { await bootstrapAllowRetry() }
    }

    private func bootstrapAllowRetry() async {
        phase = .loading
        // 重新走一遍完整启动，不保留失败路径上的半初始化服务。
        core = nil
        bootstrapping = false
        await bootstrap()
    }

    // MARK: - 网络

    private func startNetworkMonitorIfNeeded() {
        guard !networkStarted else { return }
        networkStarted = true
        networkMonitor.onChange = { [weak self] snapshot in
            Task { @MainActor [weak self] in
                guard let self, let core = self.core else { return }
                await core.updateNetworkState(snapshot)
            }
        }
        networkMonitor.start()
    }

    // MARK: - 设置

    /// 立即更新内存中的设置并防抖写入 Core（LocalSettings 唯一事实来源）。
    func updateSettings(_ mutate: (inout LocalSettingsDto) -> Void) {
        guard var current = settings else { return }
        mutate(&current)
        settings = current
        scheduleSave(current)
    }

    private func scheduleSave(_ value: LocalSettingsDto) {
        settingsSaveGeneration += 1
        let generation = settingsSaveGeneration
        settingsSaveTask?.cancel()
        settingsSaveTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 350_000_000)
            guard !Task.isCancelled else { return }
            await self?.persistSettings(value, generation: generation)
        }
    }

    func flushSettings() async {
        settingsSaveTask?.cancel()
        guard let snapshot = settings else { return }
        let generation = settingsSaveGeneration
        await persistSettings(snapshot, generation: generation)
    }

    private func persistSettings(_ value: LocalSettingsDto, generation: Int) async {
        guard let core else { return }
        do {
            _ = try await core.saveLocalSettings(value)
            if generation == settingsSaveGeneration {
                await core.applyDiagnosticsConfig(
                    enabled: value.diagnosticsEnabled,
                    verbose: value.diagnosticsVerbose
                )
            }
        } catch {
            // 保存失败保留内存值，下一轮写入或重启后由 Core 恢复事实来源。
        }
    }
}
