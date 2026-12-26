//! Apple 手绘主题 C ABI 适配。
//!
//! 手绘资源解码、校验、设备本地持久化与时间采样归 Rust Core 的
//! `writer_core::handdrawn::ThemeStore`；这里只提供 Apple 静态库可调用的
//! C ABI 包装（`Harmony` 的等效入口在 `writer_core::ffi::handdrawn_ops`，
//! 该模块由 `harmony-ffi` feature 开启，Apple 不引入 Harmony FFI 全局单例）。
//!
//! 所有返回 JSON 的函数返回调用方所有权的 C 字符串，必须用
//! `sujian_apple_free_string` 释放。错误信封与 Harmony 一致：
//! `{"success":false,"errorCode":...,"userMessage":...}`。

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use writer_core::handdrawn::ThemeStore;

static THEME: Mutex<Option<(PathBuf, ThemeStore)>> = Mutex::new(None);

fn c_str_to_rust(s: *const c_char) -> Result<String, i32> {
    if s.is_null() {
        return Err(-1);
    }
    // SAFETY: s is non-null; the C ABI caller guarantees a valid NUL-terminated UTF-8 string.
    let text = unsafe { CStr::from_ptr(s) }.to_str().map_err(|_| -2)?;
    Ok(text.to_string())
}

fn ok_json<T: serde::Serialize>(data: T) -> *mut c_char {
    let envelope = serde_json::json!({
        "success": true,
        "data": data
    });
    let s = serde_json::to_string(&envelope)
        .unwrap_or_else(|_| r#"{"success":false,"errorCode":"SERDE_ERROR"}"#.to_string());
    CString::new(s).unwrap_or_default().into_raw()
}

fn err_json(code: &str, msg: &str) -> *mut c_char {
    let envelope = serde_json::json!({
        "success": false,
        "errorCode": code,
        "userMessage": msg
    });
    let s = serde_json::to_string(&envelope).unwrap_or_else(|_| {
        format!(
            r#"{{"success":false,"errorCode":"{}","userMessage":"{}"}}"#,
            code, msg
        )
    });
    CString::new(s).unwrap_or_default().into_raw()
}

fn with_theme<T: serde::Serialize>(
    root: *const c_char,
    action: impl FnOnce(&mut ThemeStore) -> Result<T, String>,
) -> *mut c_char {
    let Ok(root) = c_str_to_rust(root) else {
        return err_json("INVALID_ARGUMENT", "Expected an app-private directory");
    };
    let root = PathBuf::from(root);
    if !root.is_absolute() {
        return err_json(
            "INVALID_ARGUMENT",
            "Expected an absolute app-private directory",
        );
    }
    let Ok(mut selected) = THEME.lock() else {
        return err_json("HANDDRAWN_THEME_ERROR", "Handdrawn theme unavailable");
    };
    if selected.as_ref().map_or(true, |(path, _)| path != &root) {
        let store = ThemeStore::open(&root).unwrap_or_else(|_| ThemeStore::empty(&root));
        *selected = Some((root, store));
    }
    let Some((_, store)) = selected.as_mut() else {
        return err_json("HANDDRAWN_THEME_ERROR", "Handdrawn theme unavailable");
    };
    match action(store) {
        Ok(data) => ok_json(data),
        Err(error) => err_json("HANDDRAWN_THEME_ERROR", &error),
    }
}

/// 读取当前设备的手绘主题选择。
///
/// # Safety
/// `root` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_state_json(
    root: *const c_char,
) -> *mut c_char {
    with_theme(root, |theme| Ok(theme.state()))
}

/// 校验并安装已复制到应用私有缓存的 `.sjart` 包。
///
/// # Safety
/// `root` 与 `source` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_import_json(
    root: *const c_char,
    source: *const c_char,
) -> *mut c_char {
    let Ok(source) = c_str_to_rust(source) else {
        return err_json("INVALID_ARGUMENT", "Expected a sandbox package path");
    };
    with_theme(root, |theme| {
        theme
            .import(Path::new(&source))
            .map_err(|error| error.to_string())
    })
}

/// 启用或停用手绘资源（保留已安装包）。
///
/// # Safety
/// `root` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_enable_json(
    root: *const c_char,
    enabled: bool,
) -> *mut c_char {
    with_theme(root, |theme| {
        theme
            .set_enabled(enabled)
            .map_err(|error| error.to_string())
    })
}

/// 启用或停用手绘图标的实时描线动画（显式预览不受影响）。
///
/// # Safety
/// `root` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_animation_json(
    root: *const c_char,
    enabled: bool,
) -> *mut c_char {
    with_theme(root, |theme| {
        theme
            .set_animations_enabled(enabled)
            .map_err(|error| error.to_string())
    })
}

/// 删除已安装包并恢复原生图标。
///
/// # Safety
/// `root` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_reset_json(
    root: *const c_char,
) -> *mut c_char {
    with_theme(root, |theme| theme.reset().map_err(|error| error.to_string()))
}

/// 采样缓存资源；`time_ms < 0` 请求静态终帧。
///
/// # Safety
/// `root` 与 `id` 必须是有效的 NUL 结尾 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_handdrawn_theme_frame_json(
    root: *const c_char,
    id: *const c_char,
    time_ms: f64,
    preview: bool,
) -> *mut c_char {
    let Ok(id) = c_str_to_rust(id) else {
        return err_json("INVALID_ARGUMENT", "Expected a semantic resource ID");
    };
    // 毫秒时间戳只用于手写采样展示，f64→f32 的精度损失在有限范围内可接受。
    #[allow(clippy::cast_possible_truncation)]
    let time = (time_ms >= 0.0 && time_ms.is_finite()).then_some(time_ms as f32);
    with_theme(root, |theme| Ok(theme.frame(&id, time, preview)))
}

/// 释放上述函数返回的 C 字符串。
///
/// # Safety
/// `ptr` 必须为 null，或由此模块 `CString::into_raw` 返回且尚未释放的指针。
#[no_mangle]
pub unsafe extern "C" fn sujian_apple_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: pointer came from CString::into_raw in this module, null-checked above.
        unsafe { drop(CString::from_raw(ptr)) };
    }
}
