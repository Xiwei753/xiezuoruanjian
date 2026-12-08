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
