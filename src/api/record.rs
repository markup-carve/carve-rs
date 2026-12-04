//! Entries of the diagnostics record (C2-A-173, C2-T-020).

use crate::diagnostic::Diagnostic;
use serde::Serialize;

/// A range in UTF-8 bytes of the source (C2-T-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Range {
    pub start_offset: usize,
    pub end_offset: usize,
}

impl Range {
    /// A source range in UTF-8 bytes.
    #[must_use]
    pub const fn new(start_offset: usize, end_offset: usize) -> Self {
        Self {
            start_offset,
            end_offset,
        }
    }
}

/// One entry of the record, with the library fields of C2-T-020. The command
/// line adds `line` and `column`; the library does not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    pub code: String,
    /// `hint`, `warning` or `error`; `info` for an import assessment.
    pub severity: String,
    /// `parse`, `render-loss`, `lint` or `import-assessment`.
    pub channel: String,
    pub message: String,
    /// An RFC 6901 pointer into the tree, where the entry is about a node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<Range>,
    /// The id of the included file the range is counted in (C2-N-063).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The HTML node name of an importer entry (C2-M-081).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreign_type: Option<String>,
    /// The include chain of an entry with `file`, outermost first (C2-N-087).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub included_by: Vec<IncludedBy>,
    /// The fields of a GFM import assessment (carve#7059).
    #[serde(flatten)]
    pub assessment: Option<Assessment>,
}

impl Entry {
    /// A diagnostic entry; optional fields start absent.
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        severity: impl Into<String>,
        channel: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: severity.into(),
            channel: channel.into(),
            message: message.into(),
            path: None,
            range: None,
            file: None,
            foreign_type: None,
            included_by: Vec::new(),
            assessment: None,
        }
    }
}

/// How a GFM import kept one source construct (carve#7059, as 0.1 carve#2792).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Assessment {
    /// The 1-based line of the construct in the input.
    pub source_line: usize,
    /// `preserved`, `normalized`, `degraded` or `dropped`.
    pub fidelity: String,
    /// `exact` or `inferred`.
    pub confidence: String,
}

impl Assessment {
    /// An assessment of a source construct.
    #[must_use]
    pub fn new(
        source_line: usize,
        fidelity: impl Into<String>,
        confidence: impl Into<String>,
    ) -> Self {
        Self {
            source_line,
            fidelity: fidelity.into(),
            confidence: confidence.into(),
        }
    }
}

/// One include directive of `includedBy` (C2-T-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct IncludedBy {
    /// The including file; absent for the top-level document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub range: Range,
}

impl IncludedBy {
    /// An include site in the diagnostic chain.
    #[must_use]
    pub const fn new(file: Option<String>, range: Range) -> Self {
        Self { file, range }
    }
}

impl From<&Diagnostic> for Entry {
    fn from(d: &Diagnostic) -> Self {
        Self {
            code: d.code.to_string(),
            severity: d.severity.to_string(),
            channel: d.channel.to_string(),
            message: d.message.clone(),
            path: d.path.clone(),
            range: d.pos.map(|p| Range {
                start_offset: p.start(),
                end_offset: p.end(),
            }),
            file: d.file.clone(),
            foreign_type: None,
            assessment: None,
            included_by: d
                .included_by
                .iter()
                .map(|site| IncludedBy {
                    file: site.file.clone(),
                    range: Range {
                        start_offset: site.start_offset,
                        end_offset: site.end_offset,
                    },
                })
                .collect(),
        }
    }
}

/// C2-T-024: keeps the first `include_diagnostics` entries whose code is an
/// include cause and returns the record with the number held back.
pub(crate) fn cap_includes(diagnostics: &[Diagnostic]) -> (Vec<Entry>, usize) {
    let mut kept = 0usize;
    let mut suppressed = 0usize;
    let mut out = Vec::with_capacity(diagnostics.len());
    for d in diagnostics {
        if crate::tables::INCLUDE_CAUSES
            .iter()
            .any(|(_, code)| *code == d.code)
        {
            if kept == crate::tables::INCLUDE_DIAGNOSTICS {
                suppressed += 1;
                continue;
            }
            kept += 1;
        }
        out.push(Entry::from(d));
    }
    (out, suppressed)
}
