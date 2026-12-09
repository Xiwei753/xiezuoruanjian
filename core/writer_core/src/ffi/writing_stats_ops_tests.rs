use super::*;
use crate::ffi::writer_core_init;
use std::ffi::CStr;
use std::sync::OnceLock;
use tempfile::TempDir;

/// 临时目录要活到进程结束：全局 Core 仍引用它，提前删会让后续 FFI 测试读到空目录。
static TEST_TEMP_DIR: OnceLock<TempDir> = OnceLock::new();

/// 与 `ffi::mod` 的并发测试共用同一个全局 Core 单例（只初始化一次）。
fn ensure_core_init() {
    if crate::ffi::APP_SERVICE.get().is_some() {
        return;
    }
    let dir = tempfile::tempdir().expect("临时目录");
    let path =
        std::ffi::CString::new(dir.path().to_str().expect("UTF-8 临时路径")).expect("CString 路径");
    // SAFETY: path 是合法的 NUL 结尾 UTF-8 C 字符串。
    let rc = unsafe { writer_core_init(path.as_ptr()) };
    assert_eq!(rc, 0, "writer_core_init 失败");
    let _ = TEST_TEMP_DIR.set(dir);
}

/// 调一次 C ABI，解析返回的 JSON 信封并释放 C 字符串。
fn call_explorer(
    preset: Option<&str>,
    custom_start: Option<&str>,
    custom_end: Option<&str>,
) -> serde_json::Value {
    let preset = preset.map(|value| std::ffi::CString::new(value).expect("preset"));
    let custom_start =
        custom_start.map(|value| std::ffi::CString::new(value).expect("custom_start"));
    let custom_end = custom_end.map(|value| std::ffi::CString::new(value).expect("custom_end"));
    let as_ptr =
        |value: &Option<std::ffi::CString>| value.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    // SAFETY: 三个参数都是 NULL 或本测试持有的合法 NUL 结尾 UTF-8 C 字符串。
    let response = unsafe {
        writer_core_get_writing_stats_explorer(
            as_ptr(&preset),
            as_ptr(&custom_start),
            as_ptr(&custom_end),
        )
    };
    // SAFETY: response 由上面的 FFI 返回，指向 NUL 结尾的 UTF-8 JSON 字符串。
    let text = unsafe { CStr::from_ptr(response) }
        .to_str()
        .expect("FFI 应返回 UTF-8 信封")
        .to_string();
    // SAFETY: response 只释放一次，之后不再使用。
    unsafe { crate::ffi::writer_core_free_string(response) };
    serde_json::from_str(&text).expect("FFI 应返回 JSON 信封")
}

#[test]
fn session_pace_ffi_preserves_null_before_first_input() {
    ensure_core_init();
    // SAFETY: this entry point takes a scalar, with no caller-owned pointers.
    let response = unsafe { writer_core_sample_writing_session_pace(i64::MAX) };
    // SAFETY: the successful initialized call returns an owned C string.
    let response = unsafe { CString::from_raw(response) };
    let value: serde_json::Value = serde_json::from_slice(response.as_bytes()).unwrap();
    assert_eq!(value["success"], true);
    assert_eq!(value["data"]["charsTyped"], 0);
    assert_eq!(value["data"]["elapsedSeconds"], 0);
    assert!(value["data"]["charsPerHour"].is_null());
}

#[test]
fn explorer_ffi_maps_invalid_arguments_to_invalid_argument() {
    ensure_core_init();
    for (preset, start, end) in [
        (None, None, None),
        (Some("lastWeek"), None, None),
        (Some("custom"), None, None),
        (Some("custom"), Some("2026-05-01"), None),
        (Some("custom"), None, Some("2026-05-31")),
        (Some("custom"), Some("2026-05-31"), Some("2026-05-01")),
        (Some("custom"), Some("not-a-date"), Some("2026-05-31")),
    ] {
        let envelope = call_explorer(preset, start, end);
        assert_eq!(
            envelope["success"], false,
            "preset={preset:?} start={start:?} end={end:?} 应被拒绝"
        );
        assert_eq!(
            envelope["errorCode"], "INVALID_ARGUMENT",
            "preset={preset:?} start={start:?} end={end:?} 的错误码"
        );
    }
}

#[test]
fn explorer_ffi_returns_snapshot_envelope() {
    ensure_core_init();
    let envelope = call_explorer(Some("last7Days"), Some("2026-05-01"), Some("2026-05-02"));
    assert_eq!(envelope["success"], true, "合法参数应成功：{envelope}");
    assert_eq!(envelope["data"]["historyScope"], "localEvents");
    assert_eq!(envelope["data"]["selected"]["preset"], "last7Days");
    assert_eq!(
        envelope["data"]["periodCards"]
            .as_array()
            .expect("四张时段卡")
            .len(),
        4
    );
}
