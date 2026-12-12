//! HarmonyOS theme resource bridge; the decoded device-local pack stays in Core.
use std::{
    os::raw::c_char,
    path::{Path, PathBuf},
    sync::Mutex,
};

use super::{c_str_to_rust, err_json, ok_json};
use crate::handdrawn::ThemeStore;

static THEME: Mutex<Option<(PathBuf, ThemeStore)>> = Mutex::new(None);

fn with_theme<T: serde::Serialize>(
    root: *const c_char,
    action: impl FnOnce(&mut ThemeStore) -> Result<T, String>,
) -> *mut c_char {
    let Ok(root) = c_str_to_rust(root) else {
        return err_json("INVALID_ARGUMENT", "Expected the app-private directory");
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
    if selected.as_ref().is_none_or(|(path, _)| path != &root) {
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

/// Read the current device's handdrawn resource selection.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_state_json(
    root: *const c_char,
) -> *mut c_char {
    with_theme(root, |theme| Ok(theme.state()))
}

/// Validate and commit a sandbox copy of the picked handdrawn package.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_import_json(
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

/// Toggle custom resources without discarding the installed package.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_enable_json(
    root: *const c_char,
    enabled: bool,
) -> *mut c_char {
    with_theme(root, |theme| {
        theme
            .set_enabled(enabled)
            .map_err(|error| error.to_string())
    })
}

/// Toggle one-shot stroke animation in UI icons; explicit previews still work.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_animation_json(
    root: *const c_char,
    enabled: bool,
) -> *mut c_char {
    with_theme(root, |theme| {
        theme
            .set_animations_enabled(enabled)
            .map_err(|error| error.to_string())
    })
}

/// Remove the installed package and restore native icons.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_reset_json(
    root: *const c_char,
) -> *mut c_char {
    with_theme(root, |theme| {
        theme.reset().map_err(|error| error.to_string())
    })
}

/// Sample the cached resource. Negative `time_ms` requests the final static frame.
///
/// # Safety
/// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
/// with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handdrawn_theme_frame_json(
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
