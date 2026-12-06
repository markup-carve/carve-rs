//! The typed errors of the library calls (C2-T-006, C2-T-040).

use crate::reader::TreeError;

/// Why a call refused. Each variant is one library error of C2-T-040, and
/// [`Error::category`] and [`Error::status`] give the command line row.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// `CarveOptionError`: an unknown option, a value the option refuses, or
    /// an option that no stage of the call reads (C2-H-137).
    Option {
        /// The option name the caller supplied.
        option: String,
        /// Why the option was refused.
        message: String,
    },
    /// `CarveInputError`: the source is longer than the `max_length` of its
    /// profile (C2-H-163), or than the positions of the tree can count.
    Input {
        /// The profile whose input bound applies.
        profile: String,
        /// The maximum source length in bytes.
        limit: usize,
    },
    /// `CarveRenderError`: a loss under `strictLosses` (C2-H-130), one code
    /// per loss in document order.
    Render {
        /// Loss codes in document order.
        codes: Vec<String>,
    },
    /// `CarveTreeError`: a tree the reader refuses (C2-A-188).
    Tree(TreeError),
    /// `CarveLayoutError`: a source-layout sidecar the reader refuses.
    Layout {
        /// The path into the layout sidecar.
        path: String,
        /// Why the value at `path` was refused.
        reason: String,
    },
    /// `CarveWriteError`: a writer loss (C2-W-134) or a failing writer.
    Write {
        /// The writer target.
        target: String,
        /// A human-readable refusal reason.
        message: String,
        /// Writer losses returned with the refusal.
        diagnostics: Vec<super::Entry>,
    },
    /// `ImportInputError`: an HTML input the importer refuses (C2-M-006).
    ImportInput {
        /// Why the import source was refused.
        message: String,
    },
    /// `ImportLimitError`: the caller's HTML node budget was exceeded.
    ImportLimit,
    /// `ImportLimitError` with limit `depth`: an HTML element nested deeper
    /// than the caller's `maxDepth` (carve-js#5846).
    ImportDepthLimit,
    /// `CarvePatchError`: a patch that cannot be applied; `path` points into
    /// the patch, or into the tree the patch gave (C2-A-167).
    Patch {
        /// The JSON pointer into the patch or tree.
        path: String,
        /// Why the patch could not be applied.
        reason: String,
    },
    /// `CarveReversiblePatchError`: a refused endpoint-bound replay.
    ReversiblePatch {
        /// Pointer into the patch or replayed result.
        path: String,
        /// Stable refusal reason.
        reason: String,
    },
    /// `CarvePreservationError`: strict table degradation.
    Preservation {
        /// The complete bounded report.
        report: Box<super::TablePreservationReport>,
    },
    /// `CarveSourcePatchError`: a stale source or malformed version 2 edit.
    SourcePatch {
        /// RFC 6901 pointer into the patch, empty for stale source.
        path: String,
        /// Stable refusal reason.
        reason: String,
    },
    /// `CarveMergeError`: an internally inconsistent merge state.
    Merge {
        /// Why the operation could not complete.
        reason: String,
    },
    /// `CarveExportError`: an export lost something under `strict_losses`;
    /// the losses with their positions.
    Export {
        /// Losses that made the export fail.
        diagnostics: Vec<super::Entry>,
    },
    /// `CarveExportError` past `maxLosses` (carve-js#5834): the losses the
    /// cap keeps, and the count of the others.
    ExportCapped {
        /// Export losses retained under the cap.
        diagnostics: Vec<super::Entry>,
        /// Number of losses omitted by the cap.
        suppressed_diagnostics: usize,
    },
    /// The call is part of the 0.2 library but this engine does not offer
    /// it yet. Not a row of C2-T-040; the command line reports it as `usage`.
    Unsupported {
        /// The unsupported library call.
        call: &'static str,
    },
}

impl Error {
    pub(crate) fn option(option: &str, message: impl Into<String>) -> Self {
        Self::Option {
            option: option.to_string(),
            message: message.into(),
        }
    }

    /// The error name of C2-T-040, as `data/cli.json` spells it.
    #[must_use]
    pub const fn spec_name(&self) -> &'static str {
        match self {
            Self::Option { .. } | Self::Unsupported { .. } => "CarveOptionError",
            Self::Input { .. } => "CarveInputError",
            Self::Render { .. } => "CarveRenderError",
            Self::Tree(_) => "CarveTreeError",
            Self::Layout { .. } => "CarveLayoutError",
            Self::Write { .. } => "CarveWriteError",
            Self::ImportInput { .. } => "ImportInputError",
            Self::ImportLimit | Self::ImportDepthLimit => "ImportLimitError",
            Self::Patch { .. } => "CarvePatchError",
            Self::ReversiblePatch { .. } => "CarveReversiblePatchError",
            Self::SourcePatch { .. } => "CarveSourcePatchError",
            Self::Preservation { .. } => "CarvePreservationError",
            Self::Merge { .. } => "CarveMergeError",
            Self::Export { .. } | Self::ExportCapped { .. } => "CarveExportError",
        }
    }

    /// The failure category of the command line (C2-T-040).
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::Option { .. } | Self::Unsupported { .. } => "usage",
            Self::Input { .. } => "input-invalid",
            Self::Render { .. }
            | Self::Export { .. }
            | Self::ExportCapped { .. }
            | Self::Preservation { .. } => "render-loss",
            Self::Tree(_)
            | Self::Layout { .. }
            | Self::Patch { .. }
            | Self::ReversiblePatch { .. }
            | Self::SourcePatch { .. }
            | Self::Merge { .. } => "ast-json-invalid",
            Self::Write { .. } => "writer-refused",
            Self::ImportInput { .. } | Self::ImportLimit | Self::ImportDepthLimit => {
                "import-input-invalid"
            }
        }
    }

    /// The budget an `ImportLimitError` names: `nodes` or `depth`.
    #[must_use]
    pub const fn import_limit(&self) -> Option<&'static str> {
        match self {
            Self::ImportLimit => Some("nodes"),
            Self::ImportDepthLimit => Some("depth"),
            _ => None,
        }
    }

    /// The RFC 6901 pointer of what the error names, into the options or the
    /// tree the call was given (C2-A-167): `/profile` for a refused option.
    #[must_use]
    pub fn path(&self) -> Option<String> {
        match self {
            Self::Option { option, .. } => {
                Some(format!("/{}", option.replace('~', "~0").replace('/', "~1")))
            }
            Self::Tree(TreeError::Json(_)) => Some(String::new()),
            Self::Patch { path, .. }
            | Self::ReversiblePatch { path, .. }
            | Self::SourcePatch { path, .. }
            | Self::Layout { path, .. }
            | Self::Tree(
                TreeError::Schema { path, .. }
                | TreeError::Reader { path, .. }
                | TreeError::Decode { path, .. },
            ) => Some(path.clone()),
            _ => None,
        }
    }

    /// The exit status of the category (C2-T-040).
    #[must_use]
    pub const fn status(&self) -> i32 {
        match self {
            Self::Render { .. }
            | Self::Write { .. }
            | Self::Export { .. }
            | Self::ExportCapped { .. }
            | Self::Preservation { .. } => 1,
            _ => 2,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Option { option, message } => write!(f, "option {option}: {message}"),
            Self::Input { profile, limit } => write!(
                f,
                "the input is longer than the {limit} bytes the profile {profile} accepts"
            ),
            Self::Render { codes } => write!(f, "the render lost content: {}", codes.join(", ")),
            Self::Tree(e) => write!(f, "{e}"),
            Self::Layout { path, reason }
            | Self::Patch { path, reason }
            | Self::ReversiblePatch { path, reason }
            | Self::SourcePatch { path, reason } => {
                write!(f, "{}: {reason}", if path.is_empty() { "/" } else { path })
            }
            Self::Write {
                target, message, ..
            } => write!(f, "writer {target}: {message}"),
            Self::ImportInput { message } => write!(f, "{message}"),
            Self::ImportLimit => write!(f, "HTML import nodes limit exceeded"),
            Self::ImportDepthLimit => write!(f, "HTML import depth limit exceeded"),
            Self::Merge { reason } => write!(f, "merge: {reason}"),
            Self::Preservation { report } => write!(
                f,
                "table preservation: {} degraded fields",
                report.total_diagnostics
            ),
            Self::Export { diagnostics } => export_lost(f, diagnostics, 0),
            Self::ExportCapped {
                diagnostics,
                suppressed_diagnostics,
            } => export_lost(f, diagnostics, *suppressed_diagnostics),
            Self::Unsupported { call } => {
                write!(f, "{call} is not available in this engine yet")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Tree(e) => Some(e),
            _ => None,
        }
    }
}

impl From<TreeError> for Error {
    fn from(e: TreeError) -> Self {
        Self::Tree(e)
    }
}

impl From<crate::RenderError> for Error {
    fn from(e: crate::RenderError) -> Self {
        match e {
            crate::RenderError::TooLong { profile, limit } => Self::Input {
                profile: profile.to_string(),
                limit,
            },
            crate::RenderError::Losses(codes) => Self::Render {
                codes: codes.into_iter().map(str::to_string).collect(),
            },
        }
    }
}

/// The message of `CarveExportError`: the total of the losses and the codes it keeps.
fn export_lost(
    f: &mut std::fmt::Formatter<'_>,
    diagnostics: &[super::Entry],
    suppressed: usize,
) -> std::fmt::Result {
    let n = diagnostics.len() + suppressed;
    let s = if n == 1 { "" } else { "s" };
    write!(f, "the export lost {n} construct{s}")?;
    if diagnostics.is_empty() {
        return Ok(());
    }
    let codes: Vec<&str> = diagnostics.iter().map(|e| e.code.as_str()).collect();
    write!(f, ": {}", codes.join(", "))
}
