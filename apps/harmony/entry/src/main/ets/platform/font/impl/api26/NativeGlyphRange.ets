// The UTF-16 overload is available from API 26. An expanded shaping cluster
// (ligature, combining mark or surrogate split) cannot be clipped in isolation.
export function isIsolatedNativeGlyph(layout: LayoutManager, start: number, end: number): boolean {
  const cluster = layout.getGlyphRangeForCharacterRange({ start: start, end: end }, TextEncoding.TEXT_ENCODING_UTF16)
  if (cluster === undefined || cluster.length !== 2) {
    return false
  }
  const glyphStart = cluster[0].start ?? -1
  const glyphEnd = cluster[0].end ?? -1
  return glyphStart >= 0 && glyphEnd === glyphStart + 1 &&
    cluster[1].start === start && cluster[1].end === end
}
