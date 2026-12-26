import Foundation

// MARK: - JSON 资源模型（与 Rust `writer_core::handdrawn` 序列化一致）

struct HanddrawnResource: Decodable, Identifiable, Equatable {
    let id: String
    let kind: String
    let animated: Bool
    let durationMs: Double
}

struct HanddrawnState: Decodable, Equatable {
    let enabled: Bool
    let animationsEnabled: Bool
    let name: String?
    let resources: [HanddrawnResource]

    static let empty = HanddrawnState(
        enabled: false,
        animationsEnabled: false,
        name: nil,
        resources: []
    )
}

struct HanddrawnColor: Decodable, Equatable {
    let role: String
    let rgba: [Int]?
}

struct HanddrawnStroke: Decodable, Equatable {
    let points: [[Double]]
}

struct HanddrawnFrame: Decodable, Equatable {
    let width: Double
    let height: Double
    let durationMs: Double
    let color: HanddrawnColor
    let strokes: [HanddrawnStroke]
}

private struct HanddrawnEnvelope<T: Decodable>: Decodable {
    let success: Bool
    let data: T?
    let errorCode: String?
    let userMessage: String?
}

private let maxHanddrawnPackageBytes = 8 * 1024 * 1024
private let handdrawnQueue = DispatchQueue(label: "com.xiwei.sujian.handdrawn", qos: .userInitiated)

private func decodeHanddrawnEnvelope<T: Decodable>(
    _ pointer: UnsafeMutablePointer<CChar>?
) throws -> HanddrawnEnvelope<T> {
    guard let pointer else {
        throw HanddrawnThemeError(message: "手绘主题返回空响应")
    }
    defer { sujian_apple_free_string(pointer) }
    let data = Data(bytes: pointer, count: Int(strlen(pointer)))
    do {
        return try JSONDecoder().decode(HanddrawnEnvelope<T>.self, from: data)
    } catch {
        throw HanddrawnThemeError(message: "手绘主题响应解析失败")
    }
}

struct HanddrawnThemeError: Error, LocalizedError, Sendable {
    let message: String

    var errorDescription: String? { message }
}

// MARK: - 设备本地手绘主题

/// Apple 端手绘主题入口。
///
/// 安装/替换/启用/停用/动画开关与帧采样全部交给 Rust Core 的
/// `ThemeStore`；Apple 只负责文件选择器抓取 `.sjart`、沙箱临时复制与
/// Canvas 帧绘制。未安装或资源缺失时所有图标回退到 SF Symbols。
@MainActor
final class HanddrawnThemeModel: ObservableObject {
    static let shared = HanddrawnThemeModel()

    @Published private(set) var state: HanddrawnState = .empty
    @Published private(set) var searchFrame: HanddrawnFrame?
    @Published private(set) var addFrame: HanddrawnFrame?
    @Published private(set) var lastError: String?

    private var rootPath: String = ""
    private var loadedRootPath: String?
    private var publication = 0

    var isEnabledWithResource: Bool {
        state.enabled && state.name != nil
    }

    var searchIconFrame: HanddrawnFrame? {
        isEnabledWithResource ? searchFrame : nil
    }

    var addIconFrame: HanddrawnFrame? {
        isEnabledWithResource ? addFrame : nil
    }

    /// 在 App 数据目录就绪后加载已安装的设备本地手绘主题。
    func initialize(root: URL) async {
        let path = root.path
        if loadedRootPath == path {
            return
        }
        rootPath = path
        loadedRootPath = path
        do {
            let loaded: HanddrawnState = try await runJSON {
                path.withCString { sujian_apple_handdrawn_theme_state_json($0) }
            }
            updateState(loaded)
        } catch {
            // 启动与原生图标不依赖可选手绘资源；资源损坏时回退即可。
            state = .empty
            searchFrame = nil
            addFrame = nil
        }
    }

    /// 导入用户从文件选择器确认的 `.sjart` 资源包。
    func importPackage(from url: URL) async {
        lastError = nil
        guard !rootPath.isEmpty else {
            lastError = "手绘主题尚未初始化"
            return
        }
        let root = rootPath
        do {
            let copied = try await Task.detached(priority: .userInitiated) {
                try Self.copySandboxPackage(from: url)
            }.value
            defer { try? FileManager.default.removeItem(at: copied) }
            let source = copied.path
            let updated: HanddrawnState = try await runJSON {
                root.withCString { rootPtr in
                    source.withCString { sourcePtr in
                        sujian_apple_handdrawn_theme_import_json(rootPtr, sourcePtr)
                    }
                }
            }
            updateState(updated)
        } catch {
            lastError = (error as? LocalizedError)?.errorDescription ?? "无法更新手绘资源，已保留当前选择。"
        }
    }

    func setEnabled(_ enabled: Bool) async {
        lastError = nil
        guard !rootPath.isEmpty else {
            lastError = "手绘主题尚未初始化"
            return
        }
        let root = rootPath
        do {
            let updated: HanddrawnState = try await runJSON {
                root.withCString { sujian_apple_handdrawn_theme_enable_json($0, enabled) }
            }
            updateState(updated)
        } catch {
            lastError = (error as? LocalizedError)?.errorDescription ?? "无法更新手绘资源开关。"
        }
    }

    func setAnimationsEnabled(_ enabled: Bool) async {
        lastError = nil
        guard !rootPath.isEmpty else {
            lastError = "手绘主题尚未初始化"
            return
        }
        let root = rootPath
        do {
            let updated: HanddrawnState = try await runJSON {
                root.withCString { sujian_apple_handdrawn_theme_animation_json($0, enabled) }
            }
            updateState(updated)
        } catch {
            lastError = (error as? LocalizedError)?.errorDescription ?? "无法更新手绘图标动画。"
        }
    }

    func reset() async {
        lastError = nil
        guard !rootPath.isEmpty else {
            lastError = "手绘主题尚未初始化"
            return
        }
        let root = rootPath
        do {
            let updated: HanddrawnState = try await runJSON {
                root.withCString { sujian_apple_handdrawn_theme_reset_json($0) }
            }
            updateState(updated)
        } catch {
            lastError = (error as? LocalizedError)?.errorDescription ?? "无法重置手绘资源。"
        }
    }

    /// 取单帧；负时间返回静态终帧。显式预览绕过启用开关。
    func frame(id: String, timeMs: Double, preview: Bool) async -> HanddrawnFrame? {
        guard !rootPath.isEmpty else { return nil }
        let root = rootPath
        do {
            let frame: HanddrawnFrame? = try await runOptionalJSON {
                root.withCString { rootPtr in
                    id.withCString { idPtr in
                        sujian_apple_handdrawn_theme_frame_json(rootPtr, idPtr, timeMs, preview)
                    }
                }
            }
            return frame
        } catch {
            return nil
        }
    }

    // MARK: - 内部

    private func updateState(_ newState: HanddrawnState) {
        state = newState
        publication += 1
        let token = publication
        if !newState.enabled {
            searchFrame = nil
            addFrame = nil
            return
        }
        Task { [weak self] in
            guard let self else { return }
            let search = await self.frame(id: "icon.search", timeMs: -1, preview: false)
            let add = await self.frame(id: "icon.add", timeMs: -1, preview: false)
            guard token == self.publication else { return }
            self.searchFrame = search
            self.addFrame = add
        }
    }

    private nonisolated static func copySandboxPackage(from url: URL) throws -> URL {
        let fileExtension = url.pathExtension.lowercased()
        guard fileExtension == "sjart" else {
            throw HanddrawnThemeError(message: "请选择 .sjart 手绘资源包")
        }
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped {
                url.stopAccessingSecurityScopedResource()
            }
        }
        let values = try url.resourceValues(forKeys: [.fileSizeKey])
        if let size = values.fileSize, size > maxHanddrawnPackageBytes {
            throw HanddrawnThemeError(message: "手绘资源包超过 8 MB 上限")
        }
        let fm = FileManager.default
        let caches = try fm.url(
            for: .cachesDirectory,
            in: .userDomainMask,
            appropriateFor: nil,
            create: true
        )
        let staging = caches.appendingPathComponent("Sujian", isDirectory: true)
        try fm.createDirectory(at: staging, withIntermediateDirectories: true)
        let destination = staging.appendingPathComponent("handdrawn-\(UUID().uuidString).sjart")
        try fm.copyItem(at: url, to: destination)
        return destination
    }

    private func runJSON<T: Decodable>(
        _ operation: @escaping @Sendable () -> UnsafeMutablePointer<CChar>?
    ) async throws -> T {
        try await withCheckedThrowingContinuation { continuation in
            handdrawnQueue.async {
                do {
                    let envelope: HanddrawnEnvelope<T> = try decodeHanddrawnEnvelope(operation())
                    if envelope.success, let data = envelope.data {
                        continuation.resume(returning: data)
                    } else {
                        continuation.resume(
                            throwing: HanddrawnThemeError(
                                message: envelope.userMessage ?? envelope.errorCode ?? "手绘主题不可用"
                            )
                        )
                    }
                } catch {
                    continuation.resume(throwing: error)
                }
            }
        }
    }

    private func runOptionalJSON<T: Decodable>(
        _ operation: @escaping @Sendable () -> UnsafeMutablePointer<CChar>?
    ) async throws -> T? {
        try await withCheckedThrowingContinuation { continuation in
            handdrawnQueue.async {
                do {
                    let envelope: HanddrawnEnvelope<T> = try decodeHanddrawnEnvelope(operation())
                    if envelope.success {
                        continuation.resume(returning: envelope.data)
                    } else {
                        continuation.resume(
                            throwing: HanddrawnThemeError(
                                message: envelope.userMessage ?? envelope.errorCode ?? "手绘主题不可用"
                            )
                        )
                    }
                } catch {
                    continuation.resume(throwing: error)
                }
            }
        }
    }
}
