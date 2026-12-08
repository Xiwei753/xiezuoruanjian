use super::{FontError, HandwritingFont};

const GLYPH: &str = r#"
{"durationMs":125.25,"strokes":[
{"startMs":0,"endMs":50,"contours":[[[0,0],[0,6],[24,6],[24,0]]],"samples":[[0,3,0,3],[24,3,50,3]],"left":[[0,6],[24,6]],"right":[[0,0],[24,0]]},
{"startMs":125.25,"endMs":125.25,"contours":[[[42,0],[42,6],[48,6],[48,0]]],"samples":[[45,3,125.25,3]],"startCap":[[42,0],[42,6],[48,6],[48,0]]}
]}"#;

// Minimal sfnt directory and head; platform-level font coverage is checked
// separately with the exporter-generated TTF, not this parser fixture.
fn fixture(glyphs: &[(u32, &str)]) -> Vec<u8> {
    let count = u32::try_from(glyphs.len()).unwrap();
    let mut sjhw = Vec::new();
    sjhw.extend(1_u16.to_be_bytes());
    sjhw.extend(0_u16.to_be_bytes());
    sjhw.extend(count.to_be_bytes());
    let mut offset = 8 + 12 * count;
    for (scalar, payload) in glyphs {
        let length = u32::try_from(payload.len()).unwrap();
        sjhw.extend(scalar.to_be_bytes());
        sjhw.extend(offset.to_be_bytes());
        sjhw.extend(length.to_be_bytes());
        offset += length;
    }
    for (_, payload) in glyphs {
        sjhw.extend(payload.as_bytes());
    }
    let mut font = vec![0; 100];
    font[..4].copy_from_slice(&[0, 1, 0, 0]);
    font[4..6].copy_from_slice(&2_u16.to_be_bytes());
    font[12..16].copy_from_slice(b"head");
    font[20..24].copy_from_slice(&44_u32.to_be_bytes());
    font[24..28].copy_from_slice(&54_u32.to_be_bytes());
    font[28..32].copy_from_slice(b"SJHW");
    font[36..40].copy_from_slice(&100_u32.to_be_bytes());
    font[40..44].copy_from_slice(&u32::try_from(sjhw.len()).unwrap().to_be_bytes());
    font[62..64].copy_from_slice(&1000_u16.to_be_bytes());
    font.extend(sjhw);
    font
}

#[test]
fn reaches_partial_then_pen_up_then_dot() {
    let font = HandwritingFont::parse(fixture(&[('𰻝' as u32, GLYPH)]))
        .unwrap()
        .unwrap();
    assert_eq!(font.units_per_em(), 1000);
    assert!(font.glyph('素').unwrap().is_none());
    let glyph = font.glyph('𰻝').unwrap().unwrap();
    assert!(glyph.outline_at(-1.).is_empty());
    let at_half = glyph.outline_at(25.);
    assert_eq!(at_half.len(), 1);
    assert_eq!(at_half[0].iter().map(|p| p.x).fold(0., f64::max), 12.);
    assert_eq!(glyph.outline_at(50.), glyph.outline_at(125.));
    assert_eq!(glyph.outline_at(125.25).len(), 2);
    assert!(std::sync::Arc::ptr_eq(
        &glyph,
        &font.glyph('𰻝').unwrap().unwrap()
    ));
}

#[test]
fn one_bad_payload_does_not_disable_the_font() {
    let font = HandwritingFont::parse(fixture(&[(48, "{"), (49, GLYPH)]))
        .unwrap()
        .unwrap();
    assert!(matches!(font.glyph('0'), Err(FontError::Glyph)));
    assert!(font.glyph('1').unwrap().is_some());
}

#[test]
fn rejects_truncated_indices_bad_offsets_and_invalid_scalars() {
    let good = fixture(&[(48, GLYPH)]);
    for (at, value) in [
        (40, u32::MAX),
        (104, 2),
        (108, 0xd800),
        (112, 19),
        (116, u32::MAX),
    ] {
        let mut bytes = good.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
        assert!(matches!(
            HandwritingFont::parse(bytes),
            Err(FontError::Malformed)
        ));
    }
    assert!(matches!(
        HandwritingFont::parse(fixture(&[(49, GLYPH), (48, GLYPH)])),
        Err(FontError::Malformed)
    ));
}

#[test]
fn normal_font_is_static_and_unknown_dynamic_version_is_explicit() {
    let mut bytes = fixture(&[(48, GLYPH)]);
    bytes[101] = 2;
    assert!(matches!(
        HandwritingFont::parse(bytes.clone()),
        Err(FontError::Version(2, 0))
    ));
    bytes[28..32].copy_from_slice(b"name");
    assert!(HandwritingFont::parse(bytes).unwrap().is_none());
    assert!(HandwritingFont::parse(Vec::new()).unwrap().is_none());
}
