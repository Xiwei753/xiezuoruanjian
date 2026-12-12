//! Locates SJHW and head without decoding or copying unrelated font tables.
use std::ops::Range;

use super::FontError;

pub(super) fn u16_at(data: &[u8], at: usize) -> Result<u16, FontError> {
    let bytes = data.get(at..).and_then(|b| b.first_chunk::<2>());
    bytes
        .copied()
        .map(u16::from_be_bytes)
        .ok_or(FontError::Malformed)
}

pub(super) fn u32_at(data: &[u8], at: usize) -> Result<u32, FontError> {
    let bytes = data.get(at..).and_then(|b| b.first_chunk::<4>());
    bytes
        .copied()
        .map(u32::from_be_bytes)
        .ok_or(FontError::Malformed)
}

pub(super) fn owned_tables(data: &[u8]) -> Result<Option<(u16, Range<usize>)>, FontError> {
    // Standalone sfnt (TTF, OpenType/CFF). Collections and web-font wrappers
    // are left to the native font loader and have no SJHW v1 interpretation.
    if !matches!(data.get(..4), Some(b"\x00\x01\x00\x00" | b"OTTO" | b"true")) {
        return Ok(None);
    }
    let count = usize::from(u16_at(data, 4)?);
    let end = 12 + count * 16;
    let directory = data.get(12..end).ok_or(FontError::Malformed)?;
    let mut handwriting = None;
    let mut head = None;
    for entry in directory.as_chunks::<16>().0 {
        let destination = match &entry[..4] {
            b"SJHW" => &mut handwriting,
            b"head" => &mut head,
            _ => continue,
        };
        let start = u32_at(entry, 8)? as usize;
        let len = u32_at(entry, 12)? as usize;
        let limit = start.checked_add(len).ok_or(FontError::Malformed)?;
        if start < end || limit > data.len() || destination.replace(start..limit).is_some() {
            return Err(FontError::Malformed);
        }
    }
    let Some(handwriting) = handwriting else {
        return Ok(None);
    };
    let head = head.ok_or(FontError::Malformed)?;
    let upm = u16_at(&data[head], 18)?;
    if !(16..=16_384).contains(&upm) {
        return Err(FontError::Malformed);
    }
    Ok(Some((upm, handwriting)))
}
