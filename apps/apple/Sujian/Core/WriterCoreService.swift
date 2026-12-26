import Foundation

/// 打开 Core 时一并读取的首屏设置/主题快照。
struct CoreSnapshot {
    let paths: ApplePaths
    let deviceId: String
    let settings: LocalSettingsDto?
    let ranges: LocalSettingsRangesDto?
    let themes: [BuiltinThemeDto]
}

enum CoreError: Error, LocalizedError {
    case notReady
    case message(String)

    static func wrap(_ error: Error) -> CoreError {
        if let core = error as? CoreError {
            return core
        }
        if let localized = error as? LocalizedError,
           let description = localized.errorDescription,
           !description.isEmpty {
            return .message(description)
        }
        return .message(String(describing: error))
    }

    var errorDescription: String? {
        switch self {
        case .notReady:
            return "Core 服务尚未就绪"
        case .message(let message):
            return message
        }
    }
}

/// 共享 Rust Core 的 Apple 封装。
///
/// 所有 UniFFI/WriterAppService 调用都在串行队列上执行，保证 Swift 侧不并发
/// 访问同一 `WriterAppService` 引用；UI 只通过 async 方法调用。正文与同步状态
/// 都由 Core 持有，这里不维护副本。
final class WriterCoreService: @unchecked Sendable {
    private let queue = DispatchQueue(label: "com.xiwei.sujian.core", qos: .userInitiated)
    private let secureStorage = KeychainSecureStorage()
    private var service: WriterAppService?

    // MARK: - 初始化

    func open() async throws -> CoreSnapshot {
        try await perform { [self] in
            let paths = try ApplePaths.prepare()
            let deviceId = AppleDevice.loadOrCreateDeviceId()
            let version = AppleDevice.appVersion
            let locale = AppleDevice.localeTag
            let timezone = AppleDevice.timezoneId
            let network = AppleNetworkSnapshot.initial

            // 诊断后端是进程级设施，必须在任何 Core 日志产生前初始化。
            let diagnosticsInit = DiagnosticsInitDto(
                logDir: paths.logDir.path,
                platform: "apple",
                deviceId: deviceId,
                appVersion: version,
                buildKey: AppleDevice.buildKey,
                locale: locale,
                timezone: timezone
            )
            do {
                try initDiagnostics(init: diagnosticsInit)
            } catch {
                // 诊断初始化失败不阻断打开作品库；后续服务调用仍尽量记录。
            }

            let initDto = PlatformInitDto(
                platform: .apple,
                appDataDir: paths.appDataRoot.path,
                cacheDir: paths.cacheDir.path,
                logDir: paths.logDir.path,
                noBackupDir: nil,
                deviceId: deviceId,
                appVersion: version,
                locale: locale,
                timezone: timezone,
                isConnected: network.isConnected,
                isMetered: network.isMetered,
                proxyHost: network.proxyHost,
                proxyPort: network.proxyPort
            )
            let svc = try openAppServiceWithSecureStorage(
                appDataRoot: paths.appDataRoot.path,
                projectsRoot: paths.projectsRoot.path,
                init: initDto,
                secureStorage: self.secureStorage
            )
            self.service = svc
            do {
                _ = try svc.ensureDeviceInfo(platform: "apple", deviceClass: AppleDevice.deviceClass)
            } catch {
                // 设备统计信息不是打开服务的必需条件，失败不阻断启动。
            }
            _ = try? svc.recoverInterruptedFullSyncState()

            let settings = try? svc.loadLocalSettings()
            let ranges = try? svc.getLocalSettingsRanges()
            let themes = svc.listBuiltinThemes()
            if let settings {
                try? svc.setDiagnosticsConfig(enabled: settings.diagnosticsEnabled, verbose: settings.diagnosticsVerbose)
            }
            return CoreSnapshot(
                paths: paths,
                deviceId: deviceId,
                settings: settings,
                ranges: ranges,
                themes: themes
            )
        }
    }

    // MARK: - 网络

    func updateNetworkState(_ snapshot: AppleNetworkSnapshot) async {
        try? await perform { [self] in
            self.service?.updateNetworkState(
                isConnected: snapshot.isConnected,
                isMetered: snapshot.isMetered,
                proxyHost: snapshot.proxyHost,
                proxyPort: snapshot.proxyPort
            )
        }
    }

    // MARK: - 设置 / 主题

    func loadLocalSettings() async throws -> LocalSettingsDto {
        try await perform { [self] in try self.withService { try $0.loadLocalSettings() } }
    }

    func saveLocalSettings(_ settings: LocalSettingsDto) async throws -> Bool {
        try await perform { [self] in
            try self.withService { try $0.saveLocalSettings(settings: settings) }
        }
    }

    func setDiagnosticsConfig(enabled: Bool, verbose: Bool) async {
        try? await perform { [self] in
            try self.withService { try $0.setDiagnosticsConfig(enabled: enabled, verbose: verbose) }
        }
    }

    // MARK: - 作品

    func listProjectSummaries() async throws -> [ProjectSummaryDto] {
        try await perform { [self] in try self.withService { try $0.listProjectSummaries() } }
    }

    func createProject(title: String) async throws -> ProjectDto {
        try await perform { [self] in try self.withService { try $0.createProject(title: title) } }
    }

    func renameProject(projectId: String, newTitle: String) async throws -> Bool {
        try await perform { [self] in
            try self.withService { try $0.renameProject(projectId: projectId, newTitle: newTitle) }
        }
    }

    func deleteProject(projectId: String) async throws -> Bool {
        try await perform { [self] in
            try self.withService { try $0.deleteProject(projectId: projectId) }
        }
    }

    // MARK: - 卷 / 章节

    func getProjectWorkspaceSnapshot(projectId: String) async throws -> ProjectWorkspaceSnapshotDto {
        try await perform { [self] in
            try self.withService { try $0.getProjectWorkspaceSnapshot(projectId: projectId) }
        }
    }

    func createVolume(projectId: String, title: String) async throws -> VolumeDto {
        try await perform { [self] in
            try self.withService { try $0.createVolume(projectId: projectId, title: title) }
        }
    }

    func renameVolume(projectId: String, volumeId: String, newTitle: String) async throws -> Bool {
        try await perform { [self] in
            try self.withService {
                try $0.renameVolume(projectId: projectId, volumeId: volumeId, newTitle: newTitle)
            }
        }
    }

    func deleteVolume(projectId: String, volumeId: String) async throws -> Bool {
        try await perform { [self] in
            try self.withService { try $0.deleteVolume(projectId: projectId, volumeId: volumeId) }
        }
    }

    func createChapter(projectId: String, volumeId: String, title: String) async throws -> ChapterMetaDto {
        try await perform { [self] in
            try self.withService {
                try $0.createChapter(projectId: projectId, volumeId: volumeId, title: title)
            }
        }
    }

    func renameChapter(
        projectId: String,
        volumeId: String,
        chapterId: String,
        newTitle: String
    ) async throws -> Bool {
        try await perform { [self] in
            try self.withService {
                try $0.renameChapter(
                    projectId: projectId,
                    volumeId: volumeId,
                    chapterId: chapterId,
                    newTitle: newTitle
                )
            }
        }
    }

    func deleteChapter(projectId: String, volumeId: String, chapterId: String) async throws -> Bool {
        try await perform { [self] in
            try self.withService {
                try $0.deleteChapter(projectId: projectId, volumeId: volumeId, chapterId: chapterId)
            }
        }
    }

    func updateChapterNote(
        projectId: String,
        volumeId: String,
        chapterId: String,
        note: String
    ) async throws -> Bool {
        try await perform { [self] in
            try self.withService {
                try $0.updateChapterNote(
                    projectId: projectId,
                    volumeId: volumeId,
                    chapterId: chapterId,
                    note: note
                )
            }
        }
    }

    func openChapter(
        projectId: String,
        volumeId: String,
        chapterId: String
    ) async throws -> ChapterContentDto {
        try await perform { [self] in
            try self.withService {
                try $0.openChapter(projectId: projectId, volumeId: volumeId, chapterId: chapterId)
            }
        }
    }

    /// 保存正文；空正文走显式 clear 接口，避免触发 Core 的空覆盖保护。
    func saveChapter(
        projectId: String,
        volumeId: String,
        chapterId: String,
        content: String,
        expectedVersion: ChapterVersionDto?
    ) async throws -> ChapterSaveReceiptDto {
        try await perform { [self] in
            try self.withService { service in
                if content.isEmpty {
                    return try service.clearChapterContentVersioned(
                        projectId: projectId,
                        volumeId: volumeId,
                        chapterId: chapterId,
                        expectedVersion: expectedVersion,
                        baseContent: nil
                    )
                }
                return try service.saveChapterContentVersioned(
                    projectId: projectId,
                    volumeId: volumeId,
                    chapterId: chapterId,
                    content: content,
                    expectedVersion: expectedVersion,
                    baseContent: nil
                )
            }
        }
    }

    // MARK: - 写作统计

    func getTodayWritingStatsSummary() async throws -> WritingStatsSummaryDto {
        try await perform { [self] in
            try self.withService { try $0.getTodayWritingStatsSummary() }
        }
    }

    func getCurrentWritingSpeed(windowSeconds: UInt32) async throws -> CurrentWritingSpeedDto {
        try await perform { [self] in
            try self.withService { try $0.getCurrentWritingSpeed(windowSeconds: windowSeconds) }
        }
    }

    func getProjectWritingLifetimeStats(projectId: String) async throws -> ProjectWritingLifetimeStatsDto {
        try await perform { [self] in
            try self.withService {
                try $0.getProjectWritingLifetimeStats(projectId: projectId)
            }
        }
    }

    // MARK: - 星图

    func listRootStarmaps() async throws -> [StarMapMetaDto] {
        try await perform { [self] in try self.withService { try $0.listRootStarmaps() } }
    }

    func createStarmap(title: String, desc: String) async throws -> StarMapMetaDto {
        try await perform { [self] in
            try self.withService { try $0.createStarmap(title: title, desc: desc) }
        }
    }

    func getStarmapGraph(starmapId: String) async throws -> StarMapGraphDto {
        try await perform { [self] in
            try self.withService { try $0.getStarmapGraph(starmapId: starmapId) }
        }
    }

    // MARK: - 内部

    private func withService<T>(_ body: (WriterAppService) throws -> T) throws -> T {
        guard let service else {
            throw CoreError.notReady
        }
        return try body(service)
    }

    private func perform<T>(_ body: @escaping () throws -> T) async throws -> T {
        try await withCheckedThrowingContinuation { continuation in
            queue.async {
                do {
                    continuation.resume(returning: try body())
                } catch {
                    continuation.resume(throwing: CoreError.wrap(error))
                }
            }
        }
    }
}
