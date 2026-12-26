//! WinUI 3 平台初始化与诊断 C ABI。
//!
//! 和 Harmony 的 `writer_core_init_harmony` 一样，平台层负责组装
//! `PlatformServices`（目录、配置存储、安全存储、网络状态、同步传输），
//! 再交给 `writer_core_init_with_services` 初始化全局 `WriterAppService`。
//! 这样 WinUI 与 Qt 共用 `writer-platform-windows` 的平台实现，不复制目录与凭据逻辑。

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;

fn c_str_to_rust(ptr: *const c_char) -> Result<String, i32> {
    if ptr.is_null() {
        return Err(-1);
    }
    // SAFETY: ptr 已在上面判空；调用方保证它指向有效的 NUL 结尾 UTF-8 字符串。
    match unsafe { CStr::from_ptr(ptr) }.to_str() {
        Ok(value) => Ok(value.to_string()),
        Err(_) => Err(-2),
    }
}

/// WinUI 3 专用 C-ABI 初始化入口。
///
/// `app_data_root` 是素笺数据根（默认 `%USERPROFILE%\.sujianxiezuo`），
/// 作品目录固定为其下的 `projects`。目录、设备 ID、缓存与日志仍然沿用
/// `writer-platform-windows` 的 `%APPDATA%` / `%LOCALAPPDATA%` /
/// `%USERPROFILE%\.sujianxiezuo\diagnostics` 约定。
///
/// 返回码：
/// - `0`  成功
/// - `-1` 参数为 null
/// - `-2` 参数含无效 UTF-8 或 NUL
/// - `-4` 平台服务或 Core bootstrap 失败
/// - `-5` `app_data_root` 为空
///
/// # Safety
/// `app_data_root` 必须是 NULL 或指向合法的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_init_winui(app_data_root: *const c_char) -> i32 {
    let root = match c_str_to_rust(app_data_root) {
        Ok(value) => value,
        Err(code) => return code,
    };
    if root.trim().is_empty() {
        log::error!("writer_core_init_winui: app_data_root is empty, refusing to init");
        return -5;
    }
    // 平台配置存储必须在 Core 读取本地设置前注入；与 Qt 的 Windows 启动链保持一致。
    writer_platform_windows::init_default_config_store();
    let services = match writer_platform_windows::create_platform_services() {
        Ok(services) => services,
        Err(error) => {
            log::error!("writer_core_init_winui: create_platform_services failed: {error}");
            return -4;
        }
    };
    let root_c = match CString::new(root) {
        Ok(value) => value,
        Err(_) => return -2,
    };
    // SAFETY: root_c 是有效的 NUL 结尾 UTF-8 字符串，services 由平台层合法构造。
    unsafe { writer_core::ffi::writer_core_init_with_services(root_c.as_ptr(), services) }
}

/// 刷新 Windows 平台网络状态并同步给 Core；返回 `writer_core_update_network_state` 的结果码。
///
/// 供 WinUI 在网络变化或定时监控时调用；初始网络状态已由
/// `create_platform_services` 注入。
///
/// # Safety
/// 无指针参数，可安全调用。
#[no_mangle]
pub unsafe extern "C" fn writer_core_refresh_network_state_winui() -> i32 {
    let state = writer_platform_windows::refresh_network_state();
    // SAFETY: 无指针参数；只把探测结果交给 Core 的线程安全更新入口。
    let connected = if state.is_connected { 1 } else { 0 };
    let metered = if state.is_metered { 1 } else { 0 };
    unsafe { writer_core::ffi::writer_core_update_network_state(connected, metered) }
}

/// 更新 WinUI 诊断运行时开关：日志始终开启，只切换 enabled / verbose。
///
/// 由设置页保存后调用，与 `LocalSettings.diagnosticsEnabled` /
/// `diagnosticsVerbose` 保持一致。返回 `0` 成功，`-1` 更新失败。
///
/// # Safety
/// 无指针参数，可安全调用。
#[no_mangle]
pub unsafe extern "C" fn writer_core_set_diagnostics_config_winui(
    enabled: i32,
    verbose: i32,
) -> i32 {
    match writer_core::set_diagnostics_config(enabled != 0, verbose != 0) {
        Ok(()) => 0,
        Err(error) => {
            log::error!("writer_core_set_diagnostics_config_winui failed: {error}");
            -1
        }
    }
}

/// 启动 WinUI 诊断日志后端。
///
/// 与 Qt 一样，日志始终开启；`log_dir`、设备、版本和地区作为归档元数据。
/// 返回 `0` 表示成功，`-1` 参数为空，`-2` 参数含无效 UTF-8。
///
/// # Safety
/// 所有指针参数必须是 NULL 或指向合法的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_init_diagnostics_winui(
    log_dir: *const c_char,
    device_id: *const c_char,
    app_version: *const c_char,
    build_key: *const c_char,
    locale: *const c_char,
    timezone: *const c_char,
) -> i32 {
    let log_dir = match c_str_to_rust(log_dir) {
        Ok(value) => value,
        Err(code) => return code,
    };
    let device_id = c_str_to_rust(device_id).unwrap_or_default();
    let app_version = c_str_to_rust(app_version).unwrap_or_default();
    let build_key = c_str_to_rust(build_key).unwrap_or_default();
    let locale = c_str_to_rust(locale).unwrap_or_default();
    let timezone = c_str_to_rust(timezone).unwrap_or_default();
    if let Err(error) = std::fs::create_dir_all(&log_dir) {
        log::error!("writer_core_init_diagnostics_winui: create log dir failed: {error}");
        return -3;
    }
    writer_diagnostics::init(writer_diagnostics::DiagnosticsConfig {
        log_dir: PathBuf::from(log_dir),
        platform_name: "windows".to_string(),
        device_id,
        app_version,
        build_key,
        locale,
        timezone,
        session_id: uuid::Uuid::new_v4().to_string(),
        enabled: true,
        verbose: false,
    });
    0
}
