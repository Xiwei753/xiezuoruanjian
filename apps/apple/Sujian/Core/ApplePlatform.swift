import Foundation
import Network
#if os(iOS)
import UIKit
#endif

// MARK: - 数据目录

/// Apple 端私有数据布局，与 Android `filesDir/sujian` 的语义对齐：
/// - `Application Support/Sujian`：应用数据根（app_data_dir）
/// - `Application Support/Sujian/projects`：projects_root
/// - `Application Support/Sujian/logs`：诊断日志目录
/// - `Caches/Sujian`：可重建缓存目录；不把用户正文放进这里
struct ApplePaths {
    let appDataRoot: URL
    let projectsRoot: URL
    let cacheDir: URL
    let logDir: URL

    static func prepare() throws -> ApplePaths {
        let fm = FileManager.default
        let support = try fm.url(
            for: .applicationSupportDirectory,
            in: .userDomainMask,
            appropriateFor: nil,
            create: true
        )
        let caches = try fm.url(
            for: .cachesDirectory,
            in: .userDomainMask,
            appropriateFor: nil,
            create: true
        )
        let appDataRoot = support.appendingPathComponent("Sujian", isDirectory: true)
        let projectsRoot = appDataRoot.appendingPathComponent("projects", isDirectory: true)
        let logs = appDataRoot.appendingPathComponent("logs", isDirectory: true)
        let cacheDir = caches.appendingPathComponent("Sujian", isDirectory: true)
        for dir in [appDataRoot, projectsRoot, logs, cacheDir] {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        return ApplePaths(
            appDataRoot: appDataRoot,
            projectsRoot: projectsRoot,
            cacheDir: cacheDir,
            logDir: logs
        )
    }
}

// MARK: - 设备身份

enum AppleDevice {
    private static let deviceIdKey = "com.xiwei.sujian.device_id"

    /// 应用级稳定设备 ID（UserDefaults）。不是硬件标识，不依赖 IDFA/IDFV。
    static func loadOrCreateDeviceId() -> String {
        let defaults = UserDefaults.standard
        if let existing = defaults.string(forKey: deviceIdKey), !existing.isEmpty {
            return existing
        }
        let generated = UUID().uuidString.lowercased()
        defaults.set(generated, forKey: deviceIdKey)
        return generated
    }

    static var appVersion: String {
        let short = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        let build = Bundle.main.infoDictionary?["CFBundleVersion"] as? String
        if let short, !short.isEmpty {
            if let build, !build.isEmpty, build != short {
                return "\(short) (\(build))"
            }
            return short
        }
        return "0.1.0"
    }

    static var buildKey: String {
        let build = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "0"
        return "apple-\(appVersion)-\(build)"
    }

    static var deviceClass: String {
        #if os(macOS)
        return "mac"
        #elseif os(iOS)
        return UIDevice.current.userInterfaceIdiom == .pad ? "tablet" : "phone"
        #else
        return "apple"
        #endif
    }

    static var localeTag: String {
        Locale.current.identifier(.bcp47)
    }

    static var timezoneId: String {
        TimeZone.current.identifier
    }
}

// MARK: - 网络状态

struct AppleNetworkSnapshot {
    let isConnected: Bool
    let isMetered: Bool
    let proxyHost: String?
    let proxyPort: UInt16?

    static let initial = AppleNetworkSnapshot(
        isConnected: true,
        isMetered: false,
        proxyHost: nil,
        proxyPort: nil
    )
}

/// 用 `NWPathMonitor` 监听连接状态；Core 的 `update_network_state` 只负责
/// 同步状态与同步能力，不决定平台能否联网。
final class NetworkMonitor: @unchecked Sendable {
    private let monitor = NWPathMonitor()
    private let queue = DispatchQueue(label: "com.xiwei.sujian.network")
    private let lock = NSLock()
    private var storedSnapshot = AppleNetworkSnapshot.initial
    var onChange: ((AppleNetworkSnapshot) -> Void)?

    var currentSnapshot: AppleNetworkSnapshot {
        lock.lock()
        defer { lock.unlock() }
        return storedSnapshot
    }

    func start() {
        monitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            let snapshot = AppleNetworkSnapshot(
                isConnected: path.status == .satisfied,
                isMetered: path.isExpensive || path.isConstrained,
                proxyHost: nil,
                proxyPort: nil
            )
            self.lock.lock()
            self.storedSnapshot = snapshot
            self.lock.unlock()
            self.onChange?(snapshot)
        }
        monitor.start(queue: queue)
    }

    func stop() {
        monitor.cancel()
    }

    deinit {
        monitor.cancel()
    }
}
