//! Correction diagnostics and user actions exposed across platform boundaries.

/// A correction suggestion tied to the exact Core text revision that produced it.
/// Byte ranges are UTF-8 half-open intervals; UI indices are computed by the platform.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionSuggestionDto {
    pub start_byte: u32,
    pub end_byte: u32,
    pub original: String,
    pub replacement: String,
    pub source: String,
    pub rule_id: String,
    pub severity: String,
    pub text_revision: u64,
}

/// Current correction resource availability under the Core app-data root.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionResourceStatusDto {
    pub model_configured: bool,
    pub model_file_available: bool,
    /// A saved path points at the retired single-file KenLM model. The caller
    /// must select a MacBERT4CSC ONNX resource directory instead.
    pub model_migration_required: bool,
    pub model_path: Option<String>,
    pub bundled_lexicon_available: bool,
    pub installed_dictionary_files: Vec<String>,
    pub missing_dictionary_files: Vec<String>,
}

/// Lifecycle status for a caller-supplied local correction model path.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionModelPathStatusDto {
    pub configured: bool,
    pub in_use: bool,
    pub deletion_eligible: bool,
}

impl TryFrom<(sujian_proof::CorrectionDiagnostic, u64)> for CorrectionSuggestionDto {
    type Error = crate::api::WriterError;

    fn try_from(
        (diagnostic, text_revision): (sujian_proof::CorrectionDiagnostic, u64),
    ) -> Result<Self, Self::Error> {
        let start_byte = u32::try_from(diagnostic.start_byte)
            .map_err(|error| crate::api::WriterError::Other(error.to_string()))?;
        let end_byte = u32::try_from(diagnostic.end_byte)
            .map_err(|error| crate::api::WriterError::Other(error.to_string()))?;
        Ok(Self {
            start_byte,
            end_byte,
            original: diagnostic.original,
            replacement: diagnostic.replacement,
            source: diagnostic.source,
            rule_id: diagnostic.rule_id,
            severity: diagnostic.severity,
            text_revision,
        })
    }
}

/// Author-declared meaning of a work-dictionary entry. Legacy string entries
/// migrate as ordinary terms; a term is protected text but never treated as a
/// person or place name.
#[derive(
    Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "camelCase")]
pub enum CorrectionDictionaryEntryKindDto {
    Term,
    Person,
    Place,
}

/// One work-dictionary entry together with its author-declared kind.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionDictionaryEntryDto {
    pub text: String,
    pub kind: CorrectionDictionaryEntryKindDto,
}

/// Author-confirmed exact spelling relation for a registered person or place.
#[derive(
    Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "camelCase")]
pub enum CorrectionEntityNameKindDto {
    /// Another legitimate spelling of the same entity. It is protected, not flagged.
    Alias,
    /// An explicitly wrong spelling that should be replaced by the canonical name.
    Misspelling,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionEntityNameDto {
    pub canonical: String,
    pub name: String,
    pub kind: CorrectionEntityNameKindDto,
}

/// One real edit mapping from an editor transaction. `old` addresses the
/// previous text revision and `new` addresses the revision supplied with the
/// edit check request. All ranges are half-open UTF-8 byte intervals.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionEditRangeDto {
    pub old_start_byte: u32,
    pub old_end_byte: u32,
    pub new_start_byte: u32,
    pub new_end_byte: u32,
}

/// A half-open UTF-8 byte range whose cached correction results are verified
/// against the text revision the snapshot was requested with.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionCheckedRangeDto {
    pub start_byte: u32,
    pub end_byte: u32,
}

/// Correction results for one chapter at a single text revision.
///
/// `suggestions` is the merged result of every checked segment; `checked_ranges`
/// reports which byte ranges are verified for that revision, so an empty
/// `suggestions` list is never mistaken for "never checked".
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionChapterSnapshotDto {
    pub text_revision: u64,
    pub suggestions: Vec<CorrectionSuggestionDto>,
    pub checked_ranges: Vec<CorrectionCheckedRangeDto>,
    /// True when a segment is dirty or still has no verified result. Restore-only
    /// responses use this to distinguish cached display from a real scan.
    pub has_unchecked_segments: bool,
}

/// Scope of an explicit user ignore action.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CorrectionIgnoreScopeDto {
    Once,
    Chapter,
    /// Exact match persisted only for the current work (legacy ABI name).
    Permanent,
    Rule,
    /// Exact match across all works in this local workspace.
    Global,
}

/// Exact persisted proofreading ignore, keyed by both rule and original text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionExactIgnoreDto {
    pub rule_id: String,
    pub original: String,
}

/// Editable exact ignores for the current work and the local workspace.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionExactIgnoresDto {
    pub work: Vec<CorrectionExactIgnoreDto>,
    pub global: Vec<CorrectionExactIgnoreDto>,
}
