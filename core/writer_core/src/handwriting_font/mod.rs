//! Reads a handwriting timeline from a standalone sfnt. Platform editors own
//! the selected font and layout; this module never changes document text.
mod sfnt;
mod timeline;

use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
    sync::{Arc, Mutex},
};

use sha2::{Digest, Sha256};

use self::sfnt::{u16_at, u32_at};
pub use self::timeline::{Glyph, Point, Stroke};

/// An invalid dynamic-font table or single-glyph payload.
#[derive(Clone, Copy, Debug, thiserror::Error)]
pub enum FontError {
    /// The sfnt or SJHW index extends outside the allowed table ranges.
    #[error("invalid SJHW font table")]
    Malformed,
    /// The font's SJHW format is not implemented by this reader.
    #[error("unsupported SJHW version {0}.{1}")]
    Version(u16, u16),
    /// The indexed payload is not a well-formed, playable glyph timeline.
    #[error("invalid SJHW glyph timeline")]
    Glyph,
}

// Retain recently decoded glyphs without accumulating an entire Chinese font
// in expanded JSON form during a long editing session.
const MAX_CACHED_GLYPHS: usize = 512;

#[derive(Default)]
struct GlyphCache {
    entries: HashMap<char, Result<Arc<Glyph>, FontError>>,
    order: VecDeque<char>,
}

/// Font-owned, lazily decoded SJHW resource. Keep one instance while its
/// corresponding native font is selected.
pub struct HandwritingFont {
    bytes: Vec<u8>,
    index: Vec<(char, Range<usize>)>,
    cache: Mutex<GlyphCache>,
    units_per_em: u16,
    content_id: [u8; 32],
}

impl HandwritingFont {
    /// Parse the sfnt directories and SJHW header/index. A font without SJHW
    /// stays usable as a native static font. No glyph payload is decoded here.
    pub fn parse(bytes: Vec<u8>) -> Result<Option<Self>, FontError> {
        let Some((units_per_em, table_range)) = sfnt::owned_tables(&bytes)? else {
            return Ok(None);
        };
        let start = table_range.start;
        let table = &bytes[table_range];
        let (major, minor) = (u16_at(table, 0)?, u16_at(table, 2)?);
        if (major, minor) != (1, 0) {
            return Err(FontError::Version(major, minor));
        }
        let count = u32_at(table, 4)? as usize;
        let entries = table.get(8..).ok_or(FontError::Malformed)?;
        if count > entries.len() / 12 || count > 0x11_0000 - 0x800 {
            return Err(FontError::Malformed);
        }
        let payload_start = 8 + count * 12;
        let mut index = Vec::with_capacity(count);
        for entry in entries.as_chunks::<12>().0.iter().take(count) {
            let scalar = char::from_u32(u32_at(entry, 0)?).ok_or(FontError::Malformed)?;
            let offset = u32_at(entry, 4)? as usize;
            let len = u32_at(entry, 8)? as usize;
            let end = offset.checked_add(len).ok_or(FontError::Malformed)?;
            if offset < payload_start
                || end > table.len()
                || len == 0
                || index.last().is_some_and(|(c, _)| *c >= scalar)
            {
                return Err(FontError::Malformed);
            }
            index.push((scalar, start + offset..start + end));
        }
        let content_id = Sha256::digest(&bytes).into();
        Ok(Some(Self {
            bytes,
            index,
            cache: Mutex::new(GlyphCache::default()),
            units_per_em,
            content_id,
        }))
    }

    /// Scale glyph space by native font pixel size divided by this value.
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// SHA-256 of the entire selected font, not just its family name.
    pub fn content_id(&self) -> [u8; 32] {
        self.content_id
    }

    /// Decode and cache only the requested Unicode scalar. An absent glyph or
    /// an invalid payload can render natively without affecting other glyphs.
    pub fn glyph(&self, scalar: char) -> Result<Option<Arc<Glyph>>, FontError> {
        let Ok(i) = self.index.binary_search_by_key(&scalar, |(c, _)| *c) else {
            return Ok(None);
        };
        let mut cache = self.cache.lock().map_err(|_| FontError::Glyph)?;
        if let Some(glyph) = cache.entries.get(&scalar) {
            return glyph.clone().map(Some);
        }
        if cache.entries.len() == MAX_CACHED_GLYPHS {
            if let Some(old) = cache.order.pop_front() {
                cache.entries.remove(&old);
            }
        }
        let glyph = serde_json::from_slice::<Glyph>(&self.bytes[self.index[i].1.clone()])
            .map_err(|_| FontError::Glyph)
            .and_then(|glyph| {
                glyph
                    .validate()
                    .then(|| Arc::new(glyph))
                    .ok_or(FontError::Glyph)
            });
        cache.order.push_back(scalar);
        cache.entries.insert(scalar, glyph.clone());
        glyph.map(Some)
    }
}

#[cfg(test)]
mod tests;
