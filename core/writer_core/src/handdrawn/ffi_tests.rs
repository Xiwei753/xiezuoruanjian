use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;
use std::ptr;

use serde_json::Value;
use tempfile::tempdir;

use crate::ffi::handdrawn_ops::*;
use crate::ffi::writer_core_free_string;

const PACKAGE: &[u8] = include_bytes!("../../tests/fixtures/handdrawn/paired.sjart");

fn cpath(path: &Path) -> CString {
    CString::new(path.to_str().unwrap()).unwrap()
}

fn reply(pointer: *mut c_char) -> Value {
    assert!(!pointer.is_null());
    // SAFETY: all theme exports allocate one valid NUL-terminated Rust string.
    let bytes = unsafe { CStr::from_ptr(pointer) }.to_bytes().to_owned();
    // SAFETY: this is the unique caller-owned pointer returned by the export.
    unsafe { writer_core_free_string(pointer) };
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn harmony_c_abi_exposes_real_import_frames_and_native_fallback() {
    let temp = tempdir().unwrap();
    let package = temp.path().join("paired.sjart");
    let root = cpath(&temp.path().join("private"));
    let source = cpath(&package);
    let icon = CString::new("icon.search").unwrap();
    let unknown = CString::new("icon.missing").unwrap();
    std::fs::write(package, PACKAGE).unwrap();

    // SAFETY: all CString allocations remain live and immutable through the calls;
    // null is supported for argument validation; each result is copied and freed.
    unsafe {
        assert_eq!(
            reply(writer_core_handdrawn_theme_state_json(ptr::null()))["success"],
            false,
        );
        assert_eq!(
            reply(writer_core_handdrawn_theme_state_json(root.as_ptr()))["data"]["enabled"],
            false,
        );
        let installed = reply(writer_core_handdrawn_theme_import_json(
            root.as_ptr(),
            source.as_ptr(),
        ));
        assert_eq!(installed["success"], true);
        assert_eq!(installed["data"]["resources"].as_array().unwrap().len(), 2);

        let still = reply(writer_core_handdrawn_theme_frame_json(
            root.as_ptr(),
            icon.as_ptr(),
            -1.0,
            false,
        ));
        let final_frame = reply(writer_core_handdrawn_theme_frame_json(
            root.as_ptr(),
            icon.as_ptr(),
            120_000.0,
            false,
        ));
        assert_eq!(still, final_frame);
        assert!(still["data"]["strokes"].as_array().unwrap().len() > 1);
        let preview = reply(writer_core_handdrawn_theme_frame_json(
            root.as_ptr(),
            icon.as_ptr(),
            10.0,
            true,
        ));
        assert_ne!(preview["data"], still["data"]);
        let live = || {
            reply(writer_core_handdrawn_theme_frame_json(
                root.as_ptr(),
                icon.as_ptr(),
                10.0,
                false,
            ))
        };
        assert_eq!(live(), still);
        assert_eq!(
            reply(writer_core_handdrawn_theme_animation_json(
                root.as_ptr(),
                true
            ))["data"]["animationsEnabled"],
            true,
        );
        assert_eq!(live(), preview);
        assert_eq!(
            reply(writer_core_handdrawn_theme_animation_json(
                root.as_ptr(),
                false
            ))["data"]["animationsEnabled"],
            false,
        );
        assert_eq!(live(), still);

        let missing = reply(writer_core_handdrawn_theme_frame_json(
            root.as_ptr(),
            unknown.as_ptr(),
            -1.0,
            false,
        ));
        assert_eq!(missing["success"], true);
        assert_eq!(missing["data"], Value::Null);

        assert_eq!(
            reply(writer_core_handdrawn_theme_enable_json(
                root.as_ptr(),
                false
            ))["data"]["enabled"],
            false
        );
        let off = reply(writer_core_handdrawn_theme_frame_json(
            root.as_ptr(),
            icon.as_ptr(),
            -1.0,
            false,
        ));
        assert_eq!(off["data"], Value::Null);
        assert_eq!(
            reply(writer_core_handdrawn_theme_frame_json(
                root.as_ptr(),
                icon.as_ptr(),
                -1.0,
                true
            )),
            still
        );
        assert!(
            reply(writer_core_handdrawn_theme_reset_json(root.as_ptr()))["data"]["resources"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
