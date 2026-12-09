//! HarmonyOS 平台初始化构造与诊断后端接入。
//!
//! Harmony 平台通过 NAPI 桥接层把目录信息传进来，构造 `PlatformInit`
//! 并启动统一日志后端。

use std::path::{Path, PathBuf};

use writer_platform_api::{PlatformInit, PlatformKind};

fn readable_file(path: &Path) -> bool {
    path.is_file() && std::fs::File::open(path).is_ok()
}

fn readable_dir(path: &Path) -> bool {
    path.is_dir() && std::fs::read_dir(path).is_ok()
}

/// 实际选中的 TLS CA 来源。只用于结构化日志，不携带路径或证书内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TlsCaSource {
    SslCertFile,
    SystemBundle,
    OpenSslCaDir,
    Missing,
}

impl TlsCaSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::SslCertFile => "ssl_cert_file",
            Self::SystemBundle => "system_bundle",
            Self::OpenSslCaDir => "openssl_ca_dir",
            Self::Missing => "missing",
        }
    }
}

/// 判断目录是否包含 OpenSSL CApath 可识别的哈希文件名（如 `9d66eef0.0`）。
///
/// 只检查目录项命名，不读取证书内容；普通目录不能仅因可读就被当作 CApath。
fn is_openssl_ca_dir(path: &Path) -> bool {
    if !readable_dir(path) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        match name.to_str() {
            Some(name) => is_openssl_ca_hash_name(name),
            None => false,
        }
    })
}

fn is_openssl_ca_hash_name(name: &str) -> bool {
    let Some((hash, suffix)) = name.split_once('.') else {
        return false;
    };
    hash.len() == 8
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        && !suffix.is_empty()
        && suffix.bytes().all(|byte| byte.is_ascii_digit())
}

/// HarmonyOS 系统 CA 的候选位置。
///
/// 华为《网络连接安全配置》要求第三方库使用系统 PEM bundle
/// `/etc/ssl/certs/cacert.pem`；有效的 `SSL_CERT_FILE` 覆盖优先。只有所有
/// bundle 都不可读时才回退到 OpenSSL 能识别的 CA 目录（CApath）。bundle 与
/// CApath 互斥，避免无效路径让整次 `GIT_OPT_SET_SSL_CERT_LOCATIONS` 失败。
/// 禁止在没有可信根时关闭 TLS 校验，未发现可用 CA 时由 Core 返回
/// `tls_ca_unavailable`。
fn resolve_tls_ca() -> (Option<PathBuf>, Option<PathBuf>, TlsCaSource) {
    // 1. 显式 SSL_CERT_FILE 覆盖；只有真实可读的文件才生效。
    if let Some(path) = std::env::var_os("SSL_CERT_FILE").map(PathBuf::from) {
        if readable_file(&path) {
            return (Some(path), None, TlsCaSource::SslCertFile);
        }
    }

    // 2. HarmonyOS 文档给出的系统 bundle 优先。
    let system_bundle = Path::new("/etc/ssl/certs/cacert.pem");
    if readable_file(system_bundle) {
        return (
            Some(system_bundle.to_path_buf()),
            None,
            TlsCaSource::SystemBundle,
        );
    }

    // 3. 其他系统兼容 bundle 仅作为回退，仍优先于 CApath。
    const OTHER_BUNDLES: &[&str] = &[
        "/system/etc/ssl/certs/cacert.pem",
        "/system/etc/security/cacert.pem",
        "/etc/security/certificates/cacert.pem",
        "/system/etc/security/certificates/cacert.pem",
        "/etc/ssl/certs/ca-certificates.crt",
    ];
    for candidate in OTHER_BUNDLES {
        let path = Path::new(candidate);
        if readable_file(path) {
            return (Some(path.to_path_buf()), None, TlsCaSource::SystemBundle);
        }
    }

    // 4. 没有可读 bundle 时才选择 OpenSSL 可用的 CApath。
    let dir_candidates = [
        Some(PathBuf::from("/etc/security/certificates")),
        Some(PathBuf::from("/system/etc/security/certificates")),
        std::env::var_os("SSL_CERT_DIR").map(PathBuf::from),
        Some(PathBuf::from("/etc/ssl/certs")),
    ];
    for path in dir_candidates.into_iter().flatten() {
        if is_openssl_ca_dir(&path) {
            return (None, Some(path), TlsCaSource::OpenSslCaDir);
        }
    }

    (None, None, TlsCaSource::Missing)
}

/// 从 Harmony 目录信息构造平台初始化结构。
pub fn create_platform_init(
    files_dir: PathBuf,
    cache_dir: PathBuf,
    device_id: String,
    app_version: String,
    locale: String,
    timezone: String,
) -> PlatformInit {
    let log_dir = cache_dir.join("log");
    let (tls_ca_bundle, tls_ca_dir, tls_ca_source) = resolve_tls_ca();
    // 只记录稳定来源枚举，不落具体路径或证书内容。
    log::info!("harmony.tls_ca_source={}", tls_ca_source.as_str());
    PlatformInit {
        platform: PlatformKind::Harmony,
        app_data_dir: files_dir,
        cache_dir,
        log_dir,
        no_backup_dir: None,
        device_id,
        app_version,
        locale,
        timezone,
        tls_ca_bundle,
        tls_ca_dir,
        tls_ca_required: true,
    }
}

// ── C-ABI diagnostics init 入口 ──

use std::ffi::CStr;
use std::os::raw::c_char;

/// 启动 HarmonyOS 的标准级日志，不读取旧 LocalSettings 日志开关。
///
/// 由 NAPI 的 `NativeInitDiagnostics` 在 Ability 首批事件前调用；目录、设备、版本和地区
/// 仍用于日志与归档元数据。`app_data_root` 保留在 ABI 中并校验，与日志配置无关。
///
/// 返回 `0` 表示成功，`-1` 表示参数为空，`-2` 表示参数含无效 UTF-8。
///
/// ## Safety
///
/// 调用方必须保证非 null 参数指向有效的 NUL-terminated UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_init_diagnostics(
    log_dir: *const c_char,
    app_data_root: *const c_char,
    device_id: *const c_char,
    app_version: *const c_char,
    build_key: *const c_char,
    locale: *const c_char,
    timezone: *const c_char,
) -> i32 {
    // SAFETY: 各参数 null 检查后再 CStr::from_ptr；调用方保证非 null 指针指向有效 NUL-terminated UTF-8。
    let log_dir_str = match c_str_to_rust(log_dir) {
        Ok(s) => s,
        Err(e) => return e,
    };
    if let Err(e) = c_str_to_rust(app_data_root) {
        return e;
    }
    let device_id_str = match c_str_to_rust(device_id) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let app_version_str = match c_str_to_rust(app_version) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let build_key_str = match c_str_to_rust(build_key) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let locale_str = match c_str_to_rust(locale) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let timezone_str = match c_str_to_rust(timezone) {
        Ok(s) => s,
        Err(e) => return e,
    };

    // session_id 在 Rust 里生成 — 每次启动唯一。
    let session_id = uuid::Uuid::new_v4().to_string();

    let config = writer_diagnostics::DiagnosticsConfig {
        log_dir: std::path::PathBuf::from(log_dir_str),
        platform_name: "harmony".to_string(),
        device_id: device_id_str,
        app_version: app_version_str,
        build_key: build_key_str,
        locale: locale_str,
        timezone: timezone_str,
        session_id,
        enabled: true,
        verbose: false,
    };
    writer_diagnostics::init(config);
    0
}

/// 将 C string 转换为 Rust `String`（init 模块私有辅助）。
///
/// ## 错误码
///
/// - `-1`：空指针
/// - `-2`：无效 UTF-8
fn c_str_to_rust(s: *const c_char) -> Result<String, i32> {
    if s.is_null() {
        return Err(-1);
    }
    // SAFETY: s is null-checked above; the C ABI caller guarantees a valid NUL-terminated UTF-8 string.
    match unsafe { CStr::from_ptr(s) }.to_str() {
        Ok(s) => Ok(s.to_string()),
        Err(_) => Err(-2),
    }
}

// ── C-ABI Harmony 专用初始化入口 ──

/// Harmony 专用 C-ABI 初始化入口。
///
/// 由 NAPI 桥接层调用，把目录/设备/版本/locale/timezone 等信息从 ArkTS 传进 Rust，
/// 构造 Harmony `PlatformServices`（含 `SyncTransportFactory`），再通过
/// `writer_core_init_with_services` 初始化同一份全局 `APP_SERVICE`。
///
/// 与 `writer_core_init` 的区别：本入口注入 `PlatformServices`（含同步传输工厂），
/// 让 Harmony 平台具备 GitHub 同步能力。`writer_core_init` 仍保留供不带同步的
/// 简单初始化场景使用。
///
/// ## 参数
///
/// 所有 `*const c_char` 参数均为 NUL-terminated UTF-8 C 字符串。`app_data_root`
/// 为 null 或空串时返回 `-5`（非法路径），不做隐式 cwd 兜底。
/// `files_dir` 为 null / 空串时回退到 `app_data_root`（两者本应指向同一 WriterCore 数据根）；
/// `cache_dir` 为 null / 空串时回退到 `app_data_root`。`device_id` / `app_version` /
/// `locale` / `timezone` 为 null 时使用空字符串。
/// `is_connected` 和 `is_metered` 来自 ArkTS 网络状态查询，是三态：
/// - `1` = 在线 / 计费
/// - `0` = 离线 / 非计费
/// - `-1` = 未知（查询失败）
///
/// 连通性为未知时不注入伪造的在线状态，`network_state` 记为 `None`。
///
/// ## 返回码
///
/// - `0`  成功
/// - `-1` `app_data_root` 为 null
/// - `-2` 任一参数含无效 UTF-8
/// - `-4` bootstrap 失败
/// - `-5` `app_data_root` 为空串（非法路径）
/// - `-6` 安全存储目录创建等本地初始化失败（不回落明文凭据路径；
///   HUKS 可用性不在启动时探测，安全能力故障在凭证操作时明确返回）
///
/// ## Safety
///
/// 调用方必须保证非 null 参数指向有效的 NUL-terminated UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_init_harmony(
    app_data_root: *const c_char,
    files_dir: *const c_char,
    cache_dir: *const c_char,
    device_id: *const c_char,
    app_version: *const c_char,
    locale: *const c_char,
    timezone: *const c_char,
    is_connected: i32,
    is_metered: i32,
) -> i32 {
    let app_data_root_str = match c_str_to_rust(app_data_root) {
        Ok(s) => s,
        Err(e) => return e,
    };
    // 明确拒绝空路径：不允许隐式以进程 cwd 作为配置目录。
    if app_data_root_str.trim().is_empty() {
        log::error!("writer_core_init_harmony: app_data_root is empty, refusing to init");
        return -5;
    }
    // files_dir 默认与 app_data_root 相同，二者应是同一个 WriterCore 数据根，
    // 这样 PlatformInit.app_data_dir 与 Core 的 app_data_root 配置契约一致。
    let files_dir_str = non_empty_or(files_dir, &app_data_root_str);
    // cache_dir 必须是真实缓存目录；缺失时回退到数据根，但记录警告。
    let cache_dir_str = match c_str_to_rust(cache_dir) {
        Ok(s) if !s.trim().is_empty() => s,
        _ => {
            log::warn!(
                "writer_core_init_harmony: cache_dir missing, falling back to app_data_root"
            );
            app_data_root_str.clone()
        }
    };
    let device_id_str = c_str_to_rust(device_id).unwrap_or_default();
    let app_version_str = c_str_to_rust(app_version).unwrap_or_default();
    let locale_str = c_str_to_rust(locale).unwrap_or_default();
    let timezone_str = c_str_to_rust(timezone).unwrap_or_default();

    let platform_init = create_platform_init(
        PathBuf::from(files_dir_str),
        PathBuf::from(cache_dir_str),
        device_id_str,
        app_version_str,
        locale_str,
        timezone_str,
    );

    // 三态网络状态：-1 = 未知，0 = 否，1 = 是。
    let connected = tri_state(is_connected);
    let metered = tri_state(is_metered);

    // 安全存储实例只在构造时建立目录；HUKS 可用性不在这里探测（Issue #924 复核），
    // 因此这里的失败只可能是目录创建等本地错误，以 -6 结束，不悄悄回退明文文件路径。
    let services =
        match super::services::create_platform_services(platform_init, connected, metered) {
            Ok(services) => services,
            Err(error) => {
                log::error!("writer_core_init_harmony: secure storage setup failed: {error}");
                return -6;
            }
        };

    // SAFETY: app_data_root_str 是有效的 NUL-terminated UTF-8 C string 的 Rust 拷贝。
    let path_c = std::ffi::CString::new(app_data_root_str).unwrap_or_default();
    // SAFETY: path_c 是有效的 NUL-terminated UTF-8 C string，services 是 Rust 端构造的合法 PlatformServices。
    unsafe { writer_core::ffi::writer_core_init_with_services(path_c.as_ptr(), services) }
}

/// 把 C ABI 的三态整数转换为 `Option<bool>`：`-1`（或任意负数）= 未知。
fn tri_state(value: i32) -> Option<bool> {
    match value {
        1 => Some(true),
        0 => Some(false),
        _ => None,
    }
}

/// 非空则用提供的路径，否则回退到默认值。
fn non_empty_or(ptr: *const c_char, default: &str) -> String {
    match c_str_to_rust(ptr) {
        Ok(s) if !s.trim().is_empty() => s,
        _ => default.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::writer_core_init_diagnostics;
    use std::{ffi::CString, fs};

    #[test]
    fn previous_disabled_settings_do_not_prevent_startup_logs() {
        let root =
            std::env::temp_dir().join(format!("harmony-diagnostics-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        let logs = root.join("logs");
        fs::create_dir_all(&data).unwrap();
        let old_settings = data.join("settings.local.json");
        let settings = r#"{"diagnosticsEnabled":false,"diagnosticsVerbose":false}"#;
        fs::write(&old_settings, settings).unwrap();

        let log_dir = CString::new(logs.to_str().unwrap()).unwrap();
        let data_root = CString::new(data.to_str().unwrap()).unwrap();
        let device = CString::new("fixture-device").unwrap();
        let build_key = CString::new("harmony-test").unwrap();
        let version = CString::new("1.0").unwrap();
        let locale = CString::new("zh-CN").unwrap();
        let timezone = CString::new("Asia/Shanghai").unwrap();
        // SAFETY: all pointers come from live NUL-terminated CString values.
        let result = unsafe {
            writer_core_init_diagnostics(
                log_dir.as_ptr(),
                data_root.as_ptr(),
                device.as_ptr(),
                version.as_ptr(),
                build_key.as_ptr(),
                locale.as_ptr(),
                timezone.as_ptr(),
            )
        };
        assert_eq!(result, 0);
        writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
            timestamp_ms: 0,
            sequence: 0,
            session_id: String::new(),
            level: writer_diagnostics::DiagnosticLevel::Debug,
            origin: writer_diagnostics::DiagnosticOrigin::App,
            event: "test.debug_excluded".to_string(),
            target: "harmony-test".to_string(),
            message: None,
            fields: Default::default(),
        });
        assert!(writer_diagnostics::flush());
        let log = fs::read_to_string(logs.join("sujian-current-harmony-test.log")).unwrap();
        assert!(log.contains("diagnostics.init"));
        assert!(!log.contains("test.debug_excluded"));
        assert_eq!(fs::read_to_string(&old_settings).unwrap(), settings);
        fs::remove_dir_all(root).unwrap();
    }
}
