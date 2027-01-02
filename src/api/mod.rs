//! The public library of the Carve 0.2 engine: the calls of `tooling.md`
//! (C2-T-005) in Rust spelling (C2-T-001). This module is the whole contract;
//! the other modules of the crate are engine internals.
//!
//! ```
//! use carve::api::{self, ParseOptions, RenderOptions};
//!
//! let html = api::render("Hello *world*", &RenderOptions::default())?;
//! assert_eq!(html, "<p>Hello <strong>world</strong></p>");
//!
//! let tree = api::parse("Hello", &ParseOptions::default())?;
//! let encoded = api::encode_tree(&tree);
//! let value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
//! assert_eq!(encoded, value.to_string()); // C2-A-217: canonical sorted members.
//! # Ok::<(), api::Error>(())
//! ```
//!
//! | `tooling.md` call | Rust |
//! |---|---|
//! | `parse` | [`parse`], [`Carve::parse`] |
//! | `parseWithDiagnostics` | [`parse_with_diagnostics`] |
//! | `parseWithLayout` | [`parse_with_layout`] |
//! | `render` | [`render`], [`render_tree`] |
//! | `renderWithDiagnostics` | [`render_with_diagnostics`], [`render_tree_with_diagnostics`] |
//! | `format`, `formatWithDiagnostics` | [`Carve::format`], [`Carve::format_with_diagnostics`] |
//! | `write`, `writeWithDiagnostics` | [`Carve::write`], [`Carve::write_with_diagnostics`], [`Carve::write_to`] |
//! | `prepareLint`, `lint` | [`prepare_lint`], [`lint`] |
//! | `importDocument` | [`import_document`] |
//! | `includeDependencies` | [`include_dependencies`] |
//! | `encodeTree`, `encodeEnvelope` | [`encode_tree`], [`encode_tree_with`], [`encode_envelope`] |
//! | `decodeTree`, `validateTree` | [`decode_tree`], [`validate_tree`] |
//! | `migrateTree` | [`migrate_tree`] |
//! | `diffTree`, `applyPatch` | [`diff_tree`], [`apply_patch`] |
//! | `createReversibleTreePatch`, `applyReversibleTreePatch`, `summarizeTreeChanges` | [`create_reversible_tree_patch`], [`apply_reversible_tree_patch`], [`summarize_tree_changes`] |
//! | `assessTablePreservation`, `renderWithTablePreservation` | [`assess_table_preservation`], [`render_with_table_preservation`] |
//! | `mergeTree` | [`merge_tree`] |
//! | `createSourcePatch`, `applySourcePatch`, `formatSourcePatch` | [`create_source_patch`], [`apply_source_patch`], [`format_source_patch`] |
//! | `renderDiff` | [`render_diff`], [`Carve::render_diff`] |
//! | `sourceFingerprint`, `treeFingerprint` | [`source_fingerprint`], [`tree_fingerprint`] |
//! | `headingId` | [`heading_id`] |
//! | `positionOf` | [`position_of`] (C2-T-041) |
//! | `VERSION`, `SPEC_VERSION`, `NODE_TYPES` | [`VERSION`], [`SPEC_VERSION`], [`NODE_TYPES`] |

mod annotation_ranges;
pub(crate) mod deep_view;
mod error;
pub mod extension;
pub mod extensions;
#[cfg(feature = "fs")]
mod fix_tree;
#[cfg(feature = "fs")]
pub(crate) use fix_tree::adds_only_code_attrs;
#[cfg(feature = "fs")]
pub(crate) use prepared_lint::parse_for_lint;
mod gfm;
#[cfg(any(feature = "unstable-incremental", carve_internal))]
mod host_identity;
mod hub;
pub(crate) use hub::opens_frontmatter;
mod img_fence;
mod import;
#[cfg(any(feature = "unstable-incremental", carve_internal))]
pub mod incremental;
mod info;
pub mod json;
pub(crate) mod json_payload;
mod json_text;
pub(crate) mod layout;
mod merge;
#[cfg(feature = "fs")]
pub(crate) use merge::{git_document, git_merge};
mod migrate;
mod node_type;
mod note_label;
mod options;
mod patch;
mod prepared_lint;
pub mod prosemirror;
mod reason;
mod record;
mod record_code;
mod record_codes;
mod render_diff;
pub(crate) mod render_view;
mod reversible_patch;
mod source_layout;
mod source_patch;
mod standard_extension;
mod table_marks;
mod table_preservation;
pub use render_diff::render_diff;
pub use render_view::{OriginKind, RenderNodeIndex, RenderOrigin, RenderView, render_view};
pub(crate) mod standard;
pub mod streaming;
mod tree_builders;
mod tree_read;
mod tree_typography;
pub mod writer;
mod writing;

pub use crate::ast::owned::Document;
pub use annotation_ranges::{AnnotationEndpoint, AnnotationRange, AnnotationRanges};
pub use json_payload::JsonPayload;

/// The node types of the owned 2.0 tree (`ast.md`), generated from
/// `data/ast-schema.json`.
pub mod ast {
    pub use crate::ast::owned::*;
    pub use crate::ast::{
        AdmonitionKind, CitationMode, CommentForm, DirectiveKind, DirectiveTocTarget,
        ExtensionForm, ImageRefForm, ImageTargetKind, LinkRefForm, LinkTargetKind, ListSpacing,
        ParagraphRole, SmartPunctuationKind, SnippetUseMode, TableCellAlign, TableCellScope,
        TableCellSpan, TableCellValign, TableColumnAlign, TableColumnResolvedAlign,
        TableColumnResolvedValign, TableColumnValign, XrefDisplay, XrefNamespace,
    };
}
mod calls;
mod host;
pub use host::StandardOptions;
mod host_parse;
mod host_render;
mod tree;
pub use crate::import::AlignmentClasses;
#[cfg(feature = "fs")]
pub use crate::include::fs;
pub use crate::include::{
    Cause, Dependency, IncludeAnswer, Includes, Region, RegionError, RegionOptions, Request,
    Resolver, include_region,
};
pub use crate::labels::Labels;
pub use crate::lint::{LintOptions, Platform, RuleSetting};
pub use crate::options::{
    CodeBlockFn, CodeBlockRenderer, CodeBlockRequest, HeadingIds, Mode, ParseOptions, Profile,
    RenderOptions, Social, SocialFn, SocialKind, SocialRequest, SocialResolver, SocialResolvers,
    SoftBreak, UrlPolicy,
};
pub use crate::reader::TreeError;
use calls::{
    check_length, clear_node_positions, finish_render, limit, parse_collecting,
    parse_with_diagnostics_full, parse_with_layout_for, refuse_losses,
};
pub use calls::{
    encode_envelope, encode_tree, encode_tree_with, include_dependencies, lint, parse,
    parse_with_diagnostics, parse_with_layout, render, render_tree, render_tree_with_diagnostics,
    render_with_diagnostics,
};
pub use error::Error;
pub use extension::{
    Attribute, AttributeValue, Channel, Content, DocumentTransform, Element, Extension,
    ExtensionDeclaration, MAX_OUTPUT_DEPTH, Output, RenderContext, RenderNodes, Renderer,
};
use host_parse::early_slots_resolved;
use host_render::{claim_opener, re_resolve_claimed};
pub use hub::ImportFormat;
#[cfg(carve_internal)]
pub use import::ImportOptions;
#[cfg(not(carve_internal))]
pub(crate) use import::ImportOptions;
pub use import::{
    Abbreviations, BbcodeImportOptions, CommonImportOptions, DjotImportOptions, GfmImportOptions,
    HtmlImportOptions, ImportAdapter, ImportTargetOptions, Imported, MarkdownDialect,
    MarkdownImportOptions, import_document,
};
#[cfg(feature = "fs")]
pub(crate) use import::{heading_aliases, rendered_ids};
pub(crate) use json_text::{read as deep_json, write as value_json};
// The directory migration of the command line; the engine's tests reach it.
#[cfg(all(not(carve_internal), feature = "fs"))]
pub(crate) use import::try_migrate_markdown_for_directory;
#[cfg(carve_internal)]
pub use import::{
    try_migrate_markdown_for_directory, try_migrate_markdown_for_directory_with_destinations,
};
pub use info::{
    NODE_TYPES, NodeTypes, Position, SPEC_VERSION, SpecVersion, VERSION, heading_id, position_of,
};
mod lint_extension;
pub use lint_extension::LintExtension;
pub use merge::{MergeConflict, MergeConflictReason, MergeResult, merge_tree};
pub use migrate::{MigrateOptions, MigrationResult, TreeEnvelope, migrate_tree};
pub use node_type::NodeType;
pub use patch::{
    JsonPatch, PatchOperation, PatchOptions, apply_patch, diff_tree, source_fingerprint,
    tree_fingerprint,
};
pub use prepared_lint::{PreparedLint, prepare_lint};
pub use reason::{
    ErrorCategory, ImportInputReason, ImportLimitOption, LayoutErrorReason, MergeErrorReason,
    OptionErrorReason, PatchErrorReason, ProseMirrorErrorReason, ReversiblePatchReason,
    SourcePatchErrorReason, TreeErrorReason,
};
pub(crate) use record::WriterMark;
pub use record::{Assessment, ByteRange, Entry, IncludedBy};
pub use record::{Confidence, DiagnosticChannel, Fidelity, Severity};
pub use record_code::RecordCode;
pub use record_codes::DiagnosticCode;
pub(crate) use reversible_patch::read_reversible_patch;
pub use reversible_patch::{
    PatchDirection, ReversibleTreePatch, TreeChange, TreeChangeKind, apply_reversible_tree_patch,
    create_reversible_tree_patch, summarize_tree_changes,
};
pub use source_layout::{
    ContinuationStyle, LayoutAttachment, LayoutEncoding, LayoutRecord, LayoutWrap, LineEndings,
    NodeLayout, SourceLayout, TableSourceFormat,
};
pub(crate) use source_patch::read_source_patch;
pub use source_patch::{
    SourceEdit, SourceMedium, SourcePatch, SourcePatchDiagnostic, SourcePatchResult,
    SourceSnapshot, apply_source_patch, create_source_patch, format_source_patch,
};
pub use standard_extension::StandardExtension;
mod writer_extension;
pub use streaming::{StreamingOptions, StreamingSession, StreamingSnapshot};
pub use table_preservation::{
    PreservationTarget, TableAssessment, TableDiagnosticCode, TableFeature,
    TablePreservationDiagnostic, TablePreservationOptions, TablePreservationReport,
    TablePreservedOutput, TableReason, TableSource, UncheckedFeature, assess_table_preservation,
    render_with_table_preservation,
};
pub use tree::{Tree, TreeSummary};
pub use tree_builders::{
    BulletListOptions, Child, IntoChildren, OrderedListOptions, TableOptions, bullet_list, code,
    code_block, emphasis, heading, link, list_item, ordered_list, paragraph, strong, table, text,
};
pub use tree_read::{TreeReadOptions, decode_tree, validate_tree};
pub use tree_typography::{TreeTypographyOptions, smart_typography_tree};
pub use writer::{
    CarveWriter, FormatOptions, HtmlWriter, WriteOptions, WriteResult, WriteTargetOptions, Writer,
    WriterResult, Writers,
};
pub use writer_extension::WriterExtension;

use crate::Arena;
use serde_json::Value;

/// Carve source as text or as bytes. Bytes are never refused for their
/// encoding: malformed UTF-8 is replaced and offsets count the input bytes
/// (C2-B-218).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input<'a> {
    /// Selects the `Text` form.
    Text(&'a str),
    /// Selects the `Bytes` form.
    Bytes(&'a [u8]),
}

/// The arena of the rendered tree, and source facts available to a render
/// from text, absent for a supplied tree.
#[derive(Clone, Copy)]
struct RenderInput<'a> {
    arena: &'a crate::Arena,
    shift_override: Option<&'a crate::heading_shift::Found>,
    source: Option<&'a [u8]>,
}

impl<'a> From<&'a str> for Input<'a> {
    fn from(s: &'a str) -> Self {
        Self::Text(s)
    }
}

impl<'a> From<&'a String> for Input<'a> {
    fn from(s: &'a String) -> Self {
        Self::Text(s)
    }
}

impl<'a> From<&'a [u8]> for Input<'a> {
    fn from(b: &'a [u8]) -> Self {
        Self::Bytes(b)
    }
}

impl<'a> From<&'a Vec<u8>> for Input<'a> {
    fn from(b: &'a Vec<u8>) -> Self {
        Self::Bytes(b)
    }
}

impl<'a, const N: usize> From<&'a [u8; N]> for Input<'a> {
    fn from(b: &'a [u8; N]) -> Self {
        Self::Bytes(b)
    }
}

impl<'a> Input<'a> {
    fn bytes(self) -> &'a [u8] {
        match self {
            Self::Text(s) => s.as_bytes(),
            Self::Bytes(b) => b,
        }
    }
}

impl Input<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Text(s) => s.len(),
            Self::Bytes(b) => b.len(),
        }
    }

    /// The text of the input; malformed UTF-8 is replaced.
    fn text(&self) -> std::borrow::Cow<'_, str> {
        match self {
            Self::Text(s) => std::borrow::Cow::Borrowed(s),
            // `from_utf8` checks a word at a time; the lossy reader goes byte by byte.
            Self::Bytes(b) => std::str::from_utf8(b)
                .map_or_else(|_| String::from_utf8_lossy(b), std::borrow::Cow::Borrowed),
        }
    }

    /// C2-B-218: moves the ranges of entries found in [`Input::text`] back
    /// to offsets of the input bytes.
    fn remap(&self, entries: &mut [Entry]) {
        let Self::Bytes(bytes) = self else { return };
        if std::str::from_utf8(bytes).is_ok() {
            return;
        }
        // (offset in the replaced text, offset in the input) at each chunk start
        let mut marks = Vec::new();
        let (mut text, mut raw) = (0usize, 0usize);
        for chunk in bytes.utf8_chunks() {
            marks.push((text, raw));
            text += chunk.valid().len();
            raw += chunk.valid().len();
            if !chunk.invalid().is_empty() {
                marks.push((text, raw));
                text += '\u{FFFD}'.len_utf8();
                raw += chunk.invalid().len();
            }
        }
        marks.push((text, raw));
        let map = |at: usize| {
            let i = marks.partition_point(|m| m.0 <= at).saturating_sub(1);
            marks.get(i).map_or(at, |&(t, r)| {
                let next = marks.get(i + 1).map_or(usize::MAX, |m| m.1);
                (r + (at - t)).min(next)
            })
        };
        let remap = |range: &mut ByteRange| {
            range.start_offset = map(range.start_offset);
            range.end_offset = map(range.end_offset);
        };
        // Only unnamed ranges refer to the caller's bytes.
        for entry in entries {
            if let Some(range) = entry.range.as_mut().filter(|_| entry.file.is_none()) {
                remap(range);
            }
            for site in &mut entry.included_by {
                if site.file.is_none() {
                    remap(&mut site.range);
                }
            }
        }
    }
}

/// How [`encode_tree_with`] writes a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct EncodeOptions {
    /// Writes `pos` on the nodes; on by default.
    pub positions: bool,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self { positions: true }
    }
}

/// The record of a lint run (C2-W-103, C2-T-031).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LintResult {
    /// The parse entries and lint findings.
    pub diagnostics: Vec<Entry>,
    /// The number of include failures held back by the cap (C2-T-024).
    pub suppressed_diagnostics: usize,
}

/// A tree with the record of its parse (C2-A-172, C2-T-024).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ParseResult {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
}

/// A parsed tree and its version-2 source-layout sidecar (C2-A-003).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LayoutResult {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
    /// The source-layout sidecar for this tree.
    pub layout: SourceLayout,
}

/// HTML with the record of its parse and render (C2-A-172, C2-H-130).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderResult {
    /// The rendered HTML.
    pub html: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
}

/// A host: the registered writers and extensions. The free
/// functions of this module are the calls of `Carve::default()`.
#[derive(Debug, Clone, Default)]
pub struct Carve {
    writers: Writers,
    extensions: extension::Registry,
    standard: standard::Standard,
    matchers: extensions::Matchers,
    host: extensions::HostFields,
    /// `host`'s quote glyphs with the apostrophe resolved.
    quote_glyphs: Option<crate::resolve::plain::QuoteGlyphs>,
    /// Each extension `enable_standard` registered, with the name that brought it.
    brought: Vec<(String, String)>,
    /// Escape opaque host output while rendering an old-only diff fragment.
    diff_inert_renderer: bool,
    /// A diff fragment is already part of a transformed whole-document view.
    diff_transformed_view: bool,
}

#[cfg(test)]
#[path = "tests/imported_tree_tests.rs"]
mod imported_tree_tests;

#[cfg(test)]
#[path = "tests/may_claim_tests.rs"]
mod may_claim_tests;
