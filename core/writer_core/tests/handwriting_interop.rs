#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use writer_core::handwriting_font::HandwritingFont;

// Explicit external fixture: the font is produced by the separate handcraft
// repository and is not embedded into the editor or this test suite.
#[test]
#[ignore = "requires SUJIAN_SJHW_SAMPLE from the handcraft compiler"]
fn reads_handcraft_generated_font() {
    let path = std::env::var_os("SUJIAN_SJHW_SAMPLE").expect("set SUJIAN_SJHW_SAMPLE");
    let bytes = std::fs::read(path).expect("read the handcraft fixture");
    let font = HandwritingFont::parse(bytes)
        .expect("read the generated sfnt")
        .expect("dynamic sample has SJHW");
    assert!(font.units_per_em() >= 16);
    for scalar in ['0', '1'] {
        let glyph = font
            .glyph(scalar)
            .expect("valid timeline")
            .expect("fixture glyph");
        assert!(glyph.duration_ms > 0.0);
        assert!(glyph.outline_at(-1.0).is_empty());
        let partial = glyph.outline_at(glyph.duration_ms * 0.5);
        let complete = glyph.outline_at(glyph.duration_ms);
        assert!(!partial.is_empty());
        assert_ne!(partial, complete);
        assert_eq!(
            complete.len(),
            glyph
                .strokes
                .iter()
                .map(|s| s.contours.len())
                .sum::<usize>()
        );
    }
    assert!(font.glyph('素').expect("valid lookup").is_none());
}

#[cfg(feature = "harmony-ffi")]
#[test]
#[ignore = "requires SUJIAN_SJHW_SAMPLE from the handcraft compiler"]
fn harmony_reveal_bridge_reads_the_same_font() {
    use std::ffi::{CStr, CString};
    use writer_core::ffi::{
        handwriting_ops::{
            writer_core_handwriting_font_available_json, writer_core_handwriting_reveal_json,
        },
        writer_core_free_string,
    };

    let path = CString::new(std::env::var("SUJIAN_SJHW_SAMPLE").unwrap()).unwrap();
    let family = CString::new("SujianTest").unwrap();
    // SAFETY: both inputs remain live and the native return value is freed below.
    unsafe {
        let status = writer_core_handwriting_font_available_json(path.as_ptr(), family.as_ptr());
        let value: serde_json::Value =
            serde_json::from_slice(CStr::from_ptr(status).to_bytes()).unwrap();
        writer_core_free_string(status);
        assert_eq!(value["data"], true);
    }
    let load = |ch: char| -> serde_json::Value {
        // SAFETY: pointers come from live CString values; the output is copied before freeing.
        unsafe {
            let ptr =
                writer_core_handwriting_reveal_json(path.as_ptr(), family.as_ptr(), ch as u32);
            let result = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap();
            writer_core_free_string(ptr);
            result
        }
    };
    for ch in ['0', '1'] {
        let data = load(ch);
        assert_eq!(data["success"], true);
        let frames = data["data"]["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 12);
        assert_ne!(frames[0], frames[11]);
        if let Ok(out) = std::env::var("SUJIAN_SJHW_REVEAL_FIXTURE_DIR") {
            std::fs::write(format!("{out}/{ch}.json"), data.to_string()).unwrap();
        }
    }
    assert!(load('素')["data"].is_null());
}
