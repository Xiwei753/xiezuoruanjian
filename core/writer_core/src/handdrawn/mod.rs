//! Device-only hand-drawn theme packages. Independent of glyphs and document state.

mod package;
mod store;

pub use package::{Color, ColorRole, Frame, FrameStroke, ResourceInfo, ResourceKind, ThemeError};
pub use store::{ThemeState, ThemeStore};

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "harmony-ffi"))]
mod ffi_tests;
