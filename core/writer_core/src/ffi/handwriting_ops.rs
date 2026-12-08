//! Read-only presentation data for the HarmonyOS native editor.
use std::{
    fs::File,
    io::Read,
    os::raw::c_char,
    sync::{Arc, Mutex},
};

use super::{c_str_to_rust, ok_json};
use crate::handwriting_font::HandwritingFont;

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FRAME_POINTS: usize = 4096;
const FRAME_COUNT: usize = 12;

type SelectedFont = Option<(String, String, Option<Arc<HandwritingFont>>)>;
static SELECTED_FONT: Mutex<SelectedFont> = Mutex::new(None);

fn load_font(path: &str, family: &str) -> Option<Arc<HandwritingFont>> {
    // The family is new for each import, even when the sandbox filename is reused.
    let mut selected = SELECTED_FONT.lock().ok()?;
    if let Some((cached_path, cached_family, cached_font)) = selected.as_ref() {
        if path == cached_path && family == cached_family {
            return cached_font.clone();
        }
    }
    let mut bytes = Vec::new();
    let font = File::open(path).ok().and_then(|file| {
        file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_FONT_BYTES {
            return None;
        }
        HandwritingFont::parse(bytes).ok().flatten().map(Arc::new)
    });
    *selected = Some((path.to_owned(), family.to_owned(), font.clone()));
    font
}

type Frame = Vec<Vec<[f64; 2]>>;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Reveal {
    units_per_em: u16,
    bounds: [f64; 4],
    frames: Vec<Frame>,
}

fn reveal(font: &HandwritingFont, scalar: char) -> Option<Reveal> {
    let glyph = font.glyph(scalar).ok().flatten()?;
    if glyph.duration_ms <= 0.0 {
        return None;
    }
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut frames = Vec::with_capacity(FRAME_COUNT);
    for step in 0..=FRAME_COUNT {
        let outline = glyph.outline_at(glyph.duration_ms * (step as f64 / FRAME_COUNT as f64));
        if outline.iter().map(Vec::len).sum::<usize>() > MAX_FRAME_POINTS {
            return None;
        }
        let mut frame = Vec::with_capacity(outline.len());
        for contour in outline {
            if contour.len() < 3 {
                continue;
            }
            let mut path = Vec::with_capacity(contour.len());
            for p in contour {
                bounds[0] = bounds[0].min(p.x);
                bounds[1] = bounds[1].min(p.y);
                bounds[2] = bounds[2].max(p.x);
                bounds[3] = bounds[3].max(p.y);
                path.push([p.x, p.y]);
            }
            frame.push(path);
        }
        // Include the completed ink in bounds, but its rendering is native.
        if step != FRAME_COUNT {
            frames.push(frame);
        }
    }
    if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
        return None;
    }
    Some(Reveal {
        units_per_em: font.units_per_em(),
        bounds,
        frames,
    })
}

/// Check whether a registered sandbox font has a playable SJHW table.
///
/// # Safety
/// Non-null pointers point to live NUL-terminated UTF-8 strings for this call.
/// The caller frees the result using `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handwriting_font_available_json(
    path: *const c_char,
    family: *const c_char,
) -> *mut c_char {
    let path = c_str_to_rust(path).ok();
    let family = c_str_to_rust(family).ok();
    ok_json(
        path.zip(family)
            .is_some_and(|(path, family)| load_font(&path, &family).is_some()),
    )
}

/// Read a single glyph's sampled SJHW reveal, or null for native static rendering.
/// Called from the Node-API worker pool; it does not depend on an editor session.
///
/// # Safety
/// Non-null pointers point to live NUL-terminated UTF-8 strings for this call.
/// The caller frees the result using `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_handwriting_reveal_json(
    path: *const c_char,
    family: *const c_char,
    scalar: u32,
) -> *mut c_char {
    let path = c_str_to_rust(path).ok();
    let family = c_str_to_rust(family).ok();
    let data = path
        .zip(family)
        .zip(char::from_u32(scalar))
        .and_then(|((path, family), scalar)| reveal(load_font(&path, &family)?.as_ref(), scalar));
    ok_json(data)
}
