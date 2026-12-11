//! The typed errors of the library calls (C2-T-006, C2-T-040), with the
//! fields and reason codes of `data/errors.json` (C2-T-080).

use super::reason::{
    ErrorCategory, ImportInputReason, ImportLimitOption, LayoutErrorReason, MergeErrorReason,
    OptionErrorReason, PatchErrorReason, ProseMirrorErrorReason, ReversiblePatchReason,
    SourcePatchErrorReason,
};
use super::{Entry, ImportFormat, TablePreservationReport};
use crate::options::Profile;
use crate::reader::TreeError;

/// Why a call refused. Each variant is one library error of C2-T-040 and
/// carries the fields of its row of `data/errors.json`; prose is only in
/// the [`Display`](std::fmt::Display) text.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// `CarveOptionError`: an unknown option, a value the option refuses, or
    /// an option that no stage of the call reads (C2-H-137).
    #[non_exhaustive]
    Option {
        /// The option or argument name as the catalog spells it.
        option: String,
        /// RFC 6901 pointer into the options, `/` and the option name.
        path: String,
        /// Why the option was refused.
        reason: OptionErrorReason,
        /// Engine prose.
        message: String,
    },
    /// `CarveInputError`: the source is longer than the `max_length` of its
    /// profile (C2-H-163), or than the positions of the tree can count.
    #[non_exhaustive]
    Input {
        /// The profile whose input bound applies.
        profile: Profile,
        /// The maximum source length in UTF-8 bytes.
        limit: usize,
    },
    /// `CarveRenderError`: a loss under `strictLosses` (C2-H-130).
    #[non_exhaustive]
    Render {
        /// The losses that caused the refusal, in the order of the record.
        diagnostics: Vec<Entry>,
    },
    /// `CarveTreeError`: a tree the reader refuses (C2-A-188).
    Tree(TreeError),
    /// `CarveLayoutError`: a source-layout sidecar the reader refuses.
    #[non_exhaustive]
    Layout {
        /// The pointer into the layout sidecar, empty for the whole record.
        path: String,
        /// Why the value at `path` was refused.
        reason: LayoutErrorReason,
        /// Engine prose.
        message: String,
    },
    /// `CarveWriteError`: a writer loss (C2-W-134) or a failing writer.
    #[non_exhaustive]
    Write {
        /// The writer target.
        target: String,
        /// Engine prose.
        message: String,
        /// Writer losses returned with the refusal.
        diagnostics: Vec<Entry>,
    },
    /// `ImportInputError`: input an importer refuses (C2-M-006).
    #[non_exhaustive]
    ImportInput {
        /// The import format.
        from: ImportFormat,
        /// Why the input was refused.
        reason: ImportInputReason,
        /// Engine prose.
        message: String,
    },
    /// `ImportLimitError`: a caller budget of the import was exceeded (C2-M-114).
    #[non_exhaustive]
    ImportLimit {
        /// The import format.
        from: ImportFormat,
        /// The option that set the budget.
        option: ImportLimitOption,
        /// The budget.
        limit: usize,
    },
    /// `CarvePatchError`: a patch that cannot be applied; `path` points into
    /// the patch, or into the tree the patch gave (C2-T-045).
    #[non_exhaustive]
    Patch {
        /// The JSON pointer into the patch or tree.
        path: String,
        /// Why the patch could not be applied.
        reason: PatchErrorReason,
        /// Engine prose.
        message: String,
    },
    /// `CarveReversiblePatchError`: a refused endpoint-bound replay (C2-T-072).
    #[non_exhaustive]
    ReversiblePatch {
        /// Pointer into the patch or replayed result.
        path: String,
        /// Why the replay was refused.
        reason: ReversiblePatchReason,
        /// Engine prose.
        message: String,
    },
    /// `CarvePreservationError`: strict table degradation (C2-T-074).
    #[non_exhaustive]
    Preservation {
        /// The complete bounded report.
        report: Box<TablePreservationReport>,
    },
    /// `CarveSourcePatchError`: a stale source or malformed version 2 edit (C2-T-068).
    #[non_exhaustive]
    SourcePatch {
        /// RFC 6901 pointer into the patch, empty for a stale source.
        path: String,
        /// Why the patch was refused.
        reason: SourcePatchErrorReason,
        /// Engine prose.
        message: String,
    },
    /// `CarveMergeError`: an internally inconsistent merge state (C2-T-063).
    #[non_exhaustive]
    Merge {
        /// Why the merge could not complete.
        reason: MergeErrorReason,
        /// Engine prose.
        message: String,
    },
    /// `CarveExportError`: an export lost something under `strict_losses`.
    #[non_exhaustive]
    Export {
        /// The losses that made the export fail, at most `max_losses`.
        diagnostics: Vec<Entry>,
        /// The number of further losses the cap left out.
        suppressed_diagnostics: usize,
    },
    /// An editor document or mapping that the `ProseMirror` bridge refuses.
    #[non_exhaustive]
    ProseMirror {
        /// JSON pointer into the document or mapping.
        pointer: String,
        /// Stable reason code.
        reason: ProseMirrorErrorReason,
        /// Explanation of the refusal.
        message: String,
    },
}

fn pointer_to(name: &str) -> String {
    format!("/{}", name.replace('~', "~0").replace('/', "~1"))
}

impl Error {
    /// A refusal of a `ProseMirror` document node or mark.
    #[must_use]
    pub fn prosemirror_document(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ProseMirror {
            pointer: pointer.into(),
            reason: ProseMirrorErrorReason::InvalidDocument,
            message: message.into(),
        }
    }

    /// A refusal of a `ProseMirror` mapping entry.
    #[must_use]
    pub fn prosemirror_mapping(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ProseMirror {
            pointer: pointer.into(),
            reason: ProseMirrorErrorReason::InvalidMapping,
            message: message.into(),
        }
    }

    pub(crate) fn at_prosemirror_pointer(self, at: &str) -> Self {
        match self {
            Self::ProseMirror {
                pointer,
                reason: ProseMirrorErrorReason::InvalidDocument,
                message,
            } if pointer.is_empty() => Self::ProseMirror {
                pointer: at.into(),
                reason: ProseMirrorErrorReason::InvalidDocument,
                message,
            },
            other => other,
        }
    }

    pub(crate) fn into_prosemirror_render(self) -> Self {
        match self {
            Self::ProseMirror {
                pointer,
                reason: ProseMirrorErrorReason::InvalidDocument,
                message,
            } => Self::ProseMirror {
                pointer,
                reason: ProseMirrorErrorReason::RenderRefused,
                message,
            },
            other => other,
        }
    }
    /// A `CarveOptionError` with `invalid-value`, for a value a host
    /// callback (a renderer, a resolver) refuses.
    #[must_use]
    pub fn option(option: &str, message: impl Into<String>) -> Self {
        Self::option_with(option, OptionErrorReason::InvalidValue, message)
    }

    /// A `CarveOptionError` with `unread-option`.
    pub(crate) fn unread_option(option: &str, message: impl Into<String>) -> Self {
        Self::option_with(option, OptionErrorReason::UnreadOption, message)
    }

    /// A `CarveOptionError` with `unknown-option`.
    pub(crate) fn unknown_option(option: &str, message: impl Into<String>) -> Self {
        Self::option_with(option, OptionErrorReason::UnknownOption, message)
    }

    /// A `CarveOptionError` with `unsupported-option`.
    pub(crate) fn unsupported_option(option: &str, message: impl Into<String>) -> Self {
        Self::option_with(option, OptionErrorReason::UnsupportedOption, message)
    }

    /// A `CarveOptionError` with the given reason.
    #[must_use]
    pub fn option_with(
        option: &str,
        reason: OptionErrorReason,
        message: impl Into<String>,
    ) -> Self {
        Self::Option {
            option: option.to_string(),
            path: pointer_to(option),
            reason,
            message: message.into(),
        }
    }

    /// A `CarveOptionError` whose `path` points below the option, into a
    /// nested value such as `/urlPolicy/deny`.
    pub(crate) fn option_at(option: &str, below: &str, message: impl Into<String>) -> Self {
        Self::Option {
            option: option.to_string(),
            path: format!("{}{below}", pointer_to(option)),
            reason: OptionErrorReason::InvalidValue,
            message: message.into(),
        }
    }

    pub(crate) fn layout(
        path: impl Into<String>,
        reason: LayoutErrorReason,
        message: impl Into<String>,
    ) -> Self {
        Self::Layout {
            path: path.into(),
            reason,
            message: message.into(),
        }
    }

    pub(crate) fn import_input(
        from: ImportFormat,
        reason: ImportInputReason,
        message: impl Into<String>,
    ) -> Self {
        Self::ImportInput {
            from,
            reason,
            message: message.into(),
        }
    }

    pub(crate) fn patch(
        path: impl Into<String>,
        reason: PatchErrorReason,
        message: impl Into<String>,
    ) -> Self {
        Self::Patch {
            path: path.into(),
            reason,
            message: message.into(),
        }
    }

    pub(crate) fn reversible_patch(
        path: impl Into<String>,
        reason: ReversiblePatchReason,
        message: impl Into<String>,
    ) -> Self {
        Self::ReversiblePatch {
            path: path.into(),
            reason,
            message: message.into(),
        }
    }

    pub(crate) fn source_patch(
        path: impl Into<String>,
        reason: SourcePatchErrorReason,
        message: impl Into<String>,
    ) -> Self {
        Self::SourcePatch {
            path: path.into(),
            reason,
            message: message.into(),
        }
    }

    pub(crate) fn write(
        target: impl Into<String>,
        message: impl Into<String>,
        diagnostics: Vec<Entry>,
    ) -> Self {
        Self::Write {
            target: target.into(),
            message: message.into(),
            diagnostics,
        }
    }

    /// The error name of C2-T-040, as `data/cli.json` spells it.
    #[must_use]
    pub const fn spec_name(&self) -> &'static str {
        match self {
            Self::Option { .. } => "CarveOptionError",
            Self::Input { .. } => "CarveInputError",
            Self::Render { .. } => "CarveRenderError",
            Self::Tree(_) => "CarveTreeError",
            Self::Layout { .. } => "CarveLayoutError",
            Self::Write { .. } => "CarveWriteError",
            Self::ImportInput { .. } => "ImportInputError",
            Self::ImportLimit { .. } => "ImportLimitError",
            Self::Patch { .. } => "CarvePatchError",
            Self::ReversiblePatch { .. } => "CarveReversiblePatchError",
            Self::SourcePatch { .. } => "CarveSourcePatchError",
            Self::Preservation { .. } => "CarvePreservationError",
            Self::Merge { .. } => "CarveMergeError",
            Self::Export { .. } => "CarveExportError",
            Self::ProseMirror { .. } => "CarveProseMirrorError",
        }
    }

    /// The failure category of the command line (C2-T-040); its
    /// [`status`](ErrorCategory::status) is the exit status.
    #[must_use]
    pub const fn category(&self) -> ErrorCategory {
        match self {
            Self::Option { .. }
            | Self::ProseMirror {
                reason: ProseMirrorErrorReason::InvalidMapping,
                ..
            } => ErrorCategory::Usage,
            Self::Input { .. } => ErrorCategory::InputInvalid,
            Self::Render { .. }
            | Self::Export { .. }
            | Self::Preservation { .. }
            | Self::ProseMirror {
                reason: ProseMirrorErrorReason::RenderRefused,
                ..
            } => ErrorCategory::RenderLoss,
            Self::Tree(_)
            | Self::Layout { .. }
            | Self::Patch { .. }
            | Self::ReversiblePatch { .. }
            | Self::SourcePatch { .. }
            | Self::Merge { .. } => ErrorCategory::AstJsonInvalid,
            Self::Write { .. } => ErrorCategory::WriterRefused,
            Self::ImportInput { .. } | Self::ImportLimit { .. } => {
                ErrorCategory::ImportInputInvalid
            }
            Self::ProseMirror { .. } => ErrorCategory::ImportInputInvalid,
        }
    }

    /// The `path` field of the error's row: an RFC 6901 pointer into the
    /// options, the tree, the patch or the sidecar the call was given (C2-A-167).
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Option { path, .. }
            | Self::Patch { path, .. }
            | Self::ReversiblePatch { path, .. }
            | Self::SourcePatch { path, .. }
            | Self::Layout { path, .. } => Some(path),
            Self::ProseMirror { pointer, .. } => Some(pointer),
            Self::Tree(e) => Some(&e.path),
            _ => None,
        }
    }

    /// The `reason` code of the error's row, for the errors that have one.
    #[must_use]
    pub fn reason(&self) -> Option<&'static str> {
        Some(match self {
            Self::Option { reason, .. } => reason.as_str(),
            Self::Tree(e) => e.reason.as_str(),
            Self::Layout { reason, .. } => reason.as_str(),
            Self::ImportInput { reason, .. } => reason.as_str(),
            Self::Patch { reason, .. } => reason.as_str(),
            Self::ReversiblePatch { reason, .. } => reason.as_str(),
            Self::SourcePatch { reason, .. } => reason.as_str(),
            Self::Merge { reason, .. } => reason.as_str(),
            Self::ProseMirror { reason, .. } => reason.as_str(),
            _ => return None,
        })
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Option {
                option, message, ..
            } => write!(f, "option {option}: {message}"),
            Self::Input { profile, limit } => write!(
                f,
                "the input is longer than the {limit} bytes the profile {} accepts",
                profile.as_str()
            ),
            Self::Render { diagnostics } => {
                let codes: Vec<&str> = diagnostics.iter().map(|e| e.code.as_str()).collect();
                write!(f, "the render lost content: {}", codes.join(", "))
            }
            Self::Tree(e) => write!(f, "{e}"),
            Self::Layout { path, message, .. }
            | Self::Patch { path, message, .. }
            | Self::ReversiblePatch { path, message, .. }
            | Self::SourcePatch { path, message, .. } => {
                write!(f, "{}: {message}", if path.is_empty() { "/" } else { path })
            }
            Self::Write {
                target, message, ..
            } => write!(f, "writer {target}: {message}"),
            Self::ImportInput { message, .. } => write!(f, "{message}"),
            Self::ImportLimit { from, option, .. } => import_limit_text(f, *from, *option),
            Self::Merge { message, .. } => write!(f, "merge: {message}"),
            Self::Preservation { report } => write!(
                f,
                "table preservation: {} degraded fields",
                report.total_diagnostics
            ),
            Self::Export {
                diagnostics,
                suppressed_diagnostics,
            } => export_lost(f, diagnostics, *suppressed_diagnostics),
            Self::ProseMirror { message, .. } => f.write_str(message),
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
                profile: profile.parse::<Profile>().ok().unwrap_or_default(),
                limit,
            },
            crate::RenderError::Losses(codes) => Self::Render {
                diagnostics: codes.into_iter().map(loss_entry).collect(),
            },
        }
    }
}

/// The message of `ImportLimitError`: the format and the budget it ran out of.
fn import_limit_text(
    f: &mut std::fmt::Formatter<'_>,
    from: ImportFormat,
    option: ImportLimitOption,
) -> std::fmt::Result {
    let budget = match option {
        ImportLimitOption::MaxDepth => "depth",
        _ => "nodes",
    };
    let format = match from {
        ImportFormat::Html => "HTML",
        ImportFormat::Markdown => "Markdown",
        ImportFormat::Gfm => "GFM",
        ImportFormat::Djot => "Djot",
        _ => "BBCode",
    };
    write!(f, "{format} import {budget} limit exceeded")
}

/// The entry of a loss the engine reported by its code alone.
pub(crate) fn loss_entry(code: &str) -> Entry {
    Entry::new(
        code,
        "error",
        "render-loss",
        format!("{code}: content was lost"),
    )
}

/// The message of `CarveExportError`: the total of the losses and the codes it keeps.
fn export_lost(
    f: &mut std::fmt::Formatter<'_>,
    diagnostics: &[Entry],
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
