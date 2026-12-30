//! Version 2 byte patches for a parsed Carve source (C2-T-066 to C2-T-069).

use super::{
    Carve, Error, FormatOptions, Input, LayoutErrorReason, LayoutResult, ParseOptions,
    SourcePatchErrorReason as Why, Tree, TreeReadOptions, WriteOptions,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod rows;
mod wire;
pub(crate) use wire::read_source_patch;

/// A half-open byte edit against the original source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceEdit {
    /// Inclusive start in the original UTF-8 bytes.
    pub start_offset: usize,
    /// Exclusive end in the original UTF-8 bytes.
    pub end_offset: usize,
    /// UTF-8 replacement text.
    pub replacement: String,
}

/// A source-bound, transportable version 2 patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourcePatch {
    /// The patch wire version, always 2 when produced here.
    pub version: u8,
    /// SHA-256 of the original source bytes.
    pub source_fingerprint: String,
    /// Length of the original source in bytes.
    pub source_bytes: usize,
    /// SHA-256 of the requested target tree.
    pub target_tree_fingerprint: String,
    /// Ordered, disjoint edits.
    pub edits: Vec<SourceEdit>,
}

/// An atomic refusal from the source patch planner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SourcePatchDiagnostic {
    /// The diagnostic code, typed where the catalogs know it.
    pub code: super::RecordCode,
    /// Pointer into the requested tree.
    pub path: String,
    /// Optional beginning of a source island.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_offset: Option<usize>,
    /// Optional end of a source island.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_offset: Option<usize>,
    /// Human-readable reason.
    pub message: String,
}

/// A patch is returned only after full readback has passed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
#[non_exhaustive]
pub enum SourcePatchResult {
    /// The patch was verified and is applicable.
    Ready {
        /// The complete patch.
        patch: SourcePatch,
        /// Parse and format diagnostics retained with the result.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        diagnostics: Vec<SourcePatchDiagnostic>,
    },
    /// No edit may be applied.
    Unresolved {
        /// Ordered refusal diagnostics.
        diagnostics: Vec<SourcePatchDiagnostic>,
    },
}

/// The source and parse facts of the same bytes. Its fields are private so a
/// caller cannot combine a tree and layout from different parses.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SourceSnapshot {
    source: Vec<u8>,
    parsed: LayoutResult,
    options: ParseOptions,
}

impl SourceSnapshot {
    /// Parses one source with its layout and retains the exact input bytes.
    ///
    /// # Errors
    ///
    /// Returns a parse error for invalid source.
    pub fn parse(source: impl AsRef<[u8]>, options: &ParseOptions) -> Result<Self, Error> {
        let source = source.as_ref().to_vec();
        let mut positional = options.clone();
        positional.positions = true;
        let parsed = super::parse_with_layout(Input::Bytes(&source), &positional)?;
        Ok(Self {
            source,
            parsed,
            options: options.clone(),
        })
    }

    /// Accepts a host-retained parse, checking that its layout and semantic
    /// tree describe the supplied bytes. Host identity may have been added.
    ///
    /// # Errors
    ///
    /// Returns a parse or layout error when the supplied facts disagree.
    pub fn from_parts(
        source: impl AsRef<[u8]>,
        parsed: LayoutResult,
        options: &ParseOptions,
    ) -> Result<Self, Error> {
        super::layout::validate(parsed.layout.as_value())?;
        let fresh = Self::parse(source, options)?;
        if parsed.layout != fresh.parsed.layout
            || !super::merge::same_readback(&parsed.tree, &fresh.parsed.tree)?
        {
            return Err(Error::layout(
                "",
                LayoutErrorReason::TreeMismatch,
                "the layout does not describe this source and tree",
            ));
        }
        Ok(Self {
            source: fresh.source,
            parsed,
            options: options.clone(),
        })
    }

    #[must_use]
    /// The exact bytes supplied to the parse.
    pub fn source(&self) -> &[u8] {
        &self.source
    }

    #[must_use]
    /// The tree read from those bytes.
    pub fn tree(&self) -> &Tree {
        &self.parsed.tree
    }

    #[must_use]
    /// The parse with its source layout and diagnostics.
    pub fn parsed_layout(&self) -> &LayoutResult {
        &self.parsed
    }
}

fn patch_error(path: impl Into<String>, reason: Why, message: &str) -> Error {
    Error::source_patch(path, reason, message)
}

/// A source [`apply_source_patch`] takes: text gives text back and bytes give
/// bytes back (C2-T-068). Sealed; implemented for `&str`, `&String`,
/// `&[u8]`, `&[u8; N]` and `&Vec<u8>`.
pub trait SourceMedium: medium::Sealed {
    /// The patched source, in the medium of the input.
    type Output;

    #[doc(hidden)]
    fn apply(self, patch: &SourcePatch) -> Result<Self::Output, Error>;
}

mod medium {
    pub trait Sealed {}
    impl Sealed for &str {}
    impl Sealed for &String {}
    impl Sealed for &[u8] {}
    impl<const N: usize> Sealed for &[u8; N] {}
    impl Sealed for &Vec<u8> {}
}

impl SourceMedium for &str {
    type Output = String;
    fn apply(self, patch: &SourcePatch) -> Result<String, Error> {
        String::from_utf8(apply_bytes(self.as_bytes(), patch)?)
            .map_err(|_| patch_error("", Why::InvalidUtf8Boundary, "an edit splits a code point"))
    }
}

impl SourceMedium for &String {
    type Output = String;
    fn apply(self, patch: &SourcePatch) -> Result<String, Error> {
        self.as_str().apply(patch)
    }
}

impl SourceMedium for &[u8] {
    type Output = Vec<u8>;
    fn apply(self, patch: &SourcePatch) -> Result<Vec<u8>, Error> {
        apply_bytes(self, patch)
    }
}

impl<const N: usize> SourceMedium for &[u8; N] {
    type Output = Vec<u8>;
    fn apply(self, patch: &SourcePatch) -> Result<Vec<u8>, Error> {
        apply_bytes(self, patch)
    }
}

impl SourceMedium for &Vec<u8> {
    type Output = Vec<u8>;
    fn apply(self, patch: &SourcePatch) -> Result<Vec<u8>, Error> {
        apply_bytes(self, patch)
    }
}

/// `applySourcePatch`: applies a patch without parsing or normalization and
/// returns text for text input, bytes for byte input (C2-T-068). The checks
/// run in the order of C2-T-068: version, byte count, fingerprints, then each
/// edit's bounds, boundaries and order.
///
/// # Errors
///
/// Returns `CarveSourcePatchError` for a stale source or malformed edit, and
/// for an edit of text input that splits a code point.
pub fn apply_source_patch<S: SourceMedium>(
    source: S,
    patch: &SourcePatch,
) -> Result<S::Output, Error> {
    source.apply(patch)
}

fn apply_bytes(source: &[u8], patch: &SourcePatch) -> Result<Vec<u8>, Error> {
    check_header(source, patch)?;
    let mut at = 0;
    let mut output = Vec::with_capacity(source.len());
    let mut insertion = false;
    let boundaries = byte_boundaries(source);
    for (index, edit) in patch.edits.iter().enumerate() {
        check_edit(edit, index, at, insertion, &boundaries)?;
        let unchanged = source.get(at..edit.start_offset).unwrap_or_default();
        output.extend_from_slice(unchanged);
        output.extend_from_slice(edit.replacement.as_bytes());
        at = edit.end_offset;
        insertion = edit.start_offset == edit.end_offset;
    }
    output.extend_from_slice(source.get(at..).unwrap_or_default());
    Ok(output)
}

fn check_header(source: &[u8], patch: &SourcePatch) -> Result<(), Error> {
    if patch.version != 2 {
        return Err(patch_error(
            "/version",
            Why::UnsupportedVersion,
            "unsupported source patch version",
        ));
    }
    if source.len() != patch.source_bytes {
        return Err(patch_error("", Why::StaleSource, "stale source byte count"));
    }
    if !valid_fingerprint(&patch.source_fingerprint) {
        return Err(patch_error(
            "/sourceFingerprint",
            Why::InvalidFingerprint,
            "invalid fingerprint",
        ));
    }
    if super::source_fingerprint(source) != patch.source_fingerprint {
        return Err(patch_error(
            "",
            Why::StaleSource,
            "stale source fingerprint",
        ));
    }
    if !valid_fingerprint(&patch.target_tree_fingerprint) {
        return Err(patch_error(
            "/targetTreeFingerprint",
            Why::InvalidFingerprint,
            "invalid fingerprint",
        ));
    }
    Ok(())
}

/// One edit against the source: within it, on UTF-8 boundaries, after the
/// edit before it, and no second insertion at one offset.
fn check_edit(
    edit: &SourceEdit,
    index: usize,
    end: usize,
    insertion: bool,
    boundaries: &[bool],
) -> Result<(), Error> {
    let start_at = || format!("/edits/{index}/startOffset");
    let end_at = || format!("/edits/{index}/endOffset");
    if edit.end_offset < edit.start_offset || edit.end_offset >= boundaries.len() {
        return Err(patch_error(end_at(), Why::OutOfBounds, "invalid end"));
    }
    let on_boundary = |at: usize| boundaries.get(at).copied().unwrap_or(false);
    if !on_boundary(edit.start_offset) {
        return Err(patch_error(
            start_at(),
            Why::InvalidUtf8Boundary,
            "invalid UTF-8 boundary",
        ));
    }
    if !on_boundary(edit.end_offset) {
        return Err(patch_error(
            end_at(),
            Why::InvalidUtf8Boundary,
            "invalid UTF-8 boundary",
        ));
    }
    if edit.start_offset < end {
        return Err(patch_error(
            start_at(),
            Why::OutOfOrderOrOverlap,
            "edits overlap or are out of order",
        ));
    }
    if insertion && edit.start_offset == end && edit.start_offset == edit.end_offset {
        return Err(patch_error(
            start_at(),
            Why::AmbiguousInsertion,
            "ambiguous insertion order",
        ));
    }
    Ok(())
}

fn valid_fingerprint(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn utf8_boundary(source: &[u8], at: usize) -> bool {
    at == source.len() || source.get(at).is_some_and(|byte| byte & 0xc0 != 0x80)
}

fn byte_boundaries(source: &[u8]) -> Vec<bool> {
    let mut valid = vec![true; source.len() + 1];
    let mut at = 0;
    while at < source.len() {
        let width = match source.get(at).copied().unwrap_or_default() {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        if width > 1
            && source
                .get(at..at + width)
                .is_some_and(|unit| std::str::from_utf8(unit).is_ok())
        {
            if let Some(interior) = valid.get_mut(at + 1..at + width) {
                interior.fill(false);
            }
            at += width;
        } else {
            at += 1;
        }
    }
    valid
}

fn unresolved(code: &str, message: impl Into<String>) -> SourcePatchResult {
    SourcePatchResult::Unresolved {
        diagnostics: vec![SourcePatchDiagnostic {
            code: code.into(),
            path: String::new(),
            start_offset: None,
            end_offset: None,
            message: message.into(),
        }],
    }
}

fn record_diagnostics(entries: &[super::Entry]) -> Vec<SourcePatchDiagnostic> {
    entries
        .iter()
        .map(|entry| SourcePatchDiagnostic {
            code: entry.code.clone(),
            path: entry.path.clone().unwrap_or_default(),
            start_offset: entry.range.as_ref().map(|range| range.start_offset),
            end_offset: entry.range.as_ref().map(|range| range.end_offset),
            message: entry.message.clone(),
        })
        .collect()
}

fn make_patch(source: &[u8], target_tree: &Tree, output: &[u8]) -> SourcePatch {
    SourcePatch {
        version: 2,
        source_fingerprint: super::source_fingerprint(source),
        source_bytes: source.len(),
        target_tree_fingerprint: super::tree_fingerprint(target_tree),
        edits: line_edits(source, output),
    }
}

fn patch_with_edits(source: &[u8], target: &Tree, edits: Vec<SourceEdit>) -> SourcePatch {
    SourcePatch {
        version: 2,
        source_fingerprint: super::source_fingerprint(source),
        source_bytes: source.len(),
        target_tree_fingerprint: super::tree_fingerprint(target),
        edits,
    }
}

/// `createSourcePatch`: plans a source edit and verifies its entire result by
/// reparsing (C2-T-066). Both trees are checked with `read` first.
///
/// # Errors
///
/// Returns a tree, parse, or write error when a required input is invalid.
pub fn create_source_patch(
    snapshot: &SourceSnapshot,
    target: &Tree,
    read: &TreeReadOptions<'_>,
) -> Result<SourcePatchResult, Error> {
    target.on_its_stack(|| plan_source_patch(snapshot, target, read))
}

fn plan_source_patch(
    snapshot: &SourceSnapshot,
    target: &Tree,
    read: &TreeReadOptions<'_>,
) -> Result<SourcePatchResult, Error> {
    super::validate_tree(&snapshot.parsed.tree, read)?;
    super::validate_tree(target, read)?;
    if super::merge::same_readback(&snapshot.parsed.tree, target)? {
        return Ok(SourcePatchResult::Ready {
            patch: make_patch(&snapshot.source, target, &snapshot.source),
            diagnostics: Vec::new(),
        });
    }
    let written = match write_target(target)? {
        Ok(written) => written,
        Err(unresolved) => return Ok(unresolved),
    };
    if let Some(edits) = leaf_edits(snapshot, target)
        && let Some(patch) = verified_patch(snapshot, target, edits)?
    {
        return Ok(SourcePatchResult::Ready {
            patch,
            diagnostics: Vec::new(),
        });
    }
    expanded_patch(snapshot, target, &written)
}

fn expanded_patch(
    snapshot: &SourceSnapshot,
    target: &Tree,
    written: &str,
) -> Result<SourcePatchResult, Error> {
    let reparsed = super::parse(Input::Text(written), &ParseOptions::default())?;
    if let Some(edits) = rows::edits(snapshot, written, &reparsed)
        && let Some(patch) = verified_patch(snapshot, target, edits)?
    {
        return Ok(SourcePatchResult::Ready {
            patch,
            diagnostics: Vec::new(),
        });
    }
    let Some(edits) = root_edits(snapshot, written, &reparsed) else {
        return Ok(unresolved(
            "unsafe-island",
            "a changed node has no safe source island",
        ));
    };
    let Some(patch) = verified_patch(snapshot, target, edits)? else {
        return Ok(unresolved(
            "readback-mismatch",
            "the candidate does not read back as the target tree",
        ));
    };
    Ok(SourcePatchResult::Ready {
        patch,
        diagnostics: Vec::new(),
    })
}

fn write_target(target: &Tree) -> Result<Result<String, SourcePatchResult>, Error> {
    match Carve::default().write(target, &WriteOptions::default()) {
        Ok(text) => Ok(Ok(text)),
        Err(Error::Write {
            message,
            diagnostics,
            ..
        }) => {
            let diagnostics = record_diagnostics(&diagnostics);
            let result = if diagnostics.is_empty() {
                unresolved("writer-refused", message)
            } else {
                SourcePatchResult::Unresolved { diagnostics }
            };
            Ok(Err(result))
        }
        Err(error) => Err(error),
    }
}

fn verified_patch(
    snapshot: &SourceSnapshot,
    target: &Tree,
    edits: Vec<SourceEdit>,
) -> Result<Option<SourcePatch>, Error> {
    let patch = patch_with_edits(&snapshot.source, target, edits);
    let Ok(candidate) = apply_bytes(&snapshot.source, &patch) else {
        return Ok(None);
    };
    let parsed = super::parse(Input::Bytes(&candidate), &snapshot.options)?;
    Ok(super::merge::same_readback(&parsed, target)?.then_some(patch))
}

fn leaf_edits(snapshot: &SourceSnapshot, target: &Tree) -> Option<Vec<SourceEdit>> {
    let old = &snapshot.parsed.tree.document().children;
    let new = &target.document().children;
    if old.len() != new.len() {
        return None;
    }
    let mut edits = Vec::new();
    for (old, new) in old.iter().zip(new.iter()) {
        if !leaf_node_edits(old, new, 0, &mut edits) {
            return None;
        }
    }
    if edits.windows(2).any(|pair| {
        pair.first()
            .zip(pair.get(1))
            .is_some_and(|(a, b)| a.end_offset > b.start_offset)
    }) {
        return None;
    }
    Some(edits)
}

fn leaf_node_edits(
    old: &crate::ast::owned::Node,
    new: &crate::ast::owned::Node,
    depth: usize,
    edits: &mut Vec<SourceEdit>,
) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    if same_node_without_position(old, new) {
        return true;
    }
    if let (crate::ast::owned::Node::Text(before), crate::ast::owned::Node::Text(after)) =
        (old, new)
    {
        return text_leaf_edit(before, after, edits);
    }
    let (Some(a), Some(b)) = (old.children(), new.children()) else {
        return false;
    };
    if a.len() != b.len() {
        return false;
    }
    let mut neutral = new.clone();
    let Some(children) = neutral.children_mut() else {
        return false;
    };
    *children = a.clone();
    if !same_node_without_position(old, &neutral) {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .all(|(old, new)| leaf_node_edits(old, new, depth + 1, edits))
}

fn text_leaf_edit(
    before: &crate::ast::owned::Text,
    after: &crate::ast::owned::Text,
    edits: &mut Vec<SourceEdit>,
) -> bool {
    if before
        .segments
        .as_ref()
        .is_some_and(|segments| segments.len() > 1)
    {
        return false;
    }
    let mut neutral = after.clone();
    neutral.value = before.value.clone();
    neutral.pos.clone_from(&before.pos);
    neutral.segments.clone_from(&before.segments);
    if neutral != *before {
        return false;
    }
    let Some(pos) = &before.pos else {
        return false;
    };
    edits.push(SourceEdit {
        start_offset: pos.start(),
        end_offset: pos.end(),
        replacement: after.value.to_string(),
    });
    true
}

/// `formatSourcePatch`: a byte patch whose application equals the formatter
/// output for text or bytes (C2-T-069).
///
/// # Errors
///
/// Returns a parse or format error when input cannot be processed.
pub fn format_source_patch<'a>(
    source: impl Into<Input<'a>>,
    options: &FormatOptions,
) -> Result<SourcePatchResult, Error> {
    let input = source.into();
    let source = match input {
        Input::Text(text) => text.as_bytes(),
        Input::Bytes(bytes) => bytes,
    };
    let host = Carve::default();
    let (parse_host, prepared) = host.prepare_format(options.clone())?;
    let written = host.format_with_diagnostics(input, options)?;
    let diagnostics = record_diagnostics(&written.diagnostics);
    if crate::write::has_loss(&written.diagnostics) {
        return Ok(SourcePatchResult::Unresolved { diagnostics });
    }
    let target = parse_host.parse(Input::Text(&written.source), &prepared.parse_options())?;
    Ok(SourcePatchResult::Ready {
        patch: make_patch(source, &target, written.source.as_bytes()),
        diagnostics,
    })
}

fn same_node_without_position(a: &crate::ast::owned::Node, b: &crate::ast::owned::Node) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    super::clear_node_positions(&mut a);
    super::clear_node_positions(&mut b);
    a == b
}

fn root_edits(
    snapshot: &SourceSnapshot,
    written: &str,
    reparsed: &Tree,
) -> Option<Vec<SourceEdit>> {
    let old = &snapshot.parsed.tree.document().children;
    let new = &reparsed.document().children;
    if old.len() != new.len() {
        let Ok(original) = Carve::default().write(&snapshot.parsed.tree, &WriteOptions::default())
        else {
            return None;
        };
        if !canonical_or_empty_source(&snapshot.source, original.as_bytes()) {
            return None;
        }
        let edits = line_edits(&snapshot.source, written.as_bytes());
        if replaces_whole_nonempty_source(&edits, snapshot.source.len()) {
            return None;
        }
        return Some(edits);
    }
    let mut edits = Vec::new();
    for (old, new) in old.iter().zip(new.iter()) {
        if same_node_without_position(old, new) {
            continue;
        }
        edits.extend(block_edits(&snapshot.source, written.as_bytes(), old, new)?);
    }
    Some(edits)
}

fn block_edits(
    source: &[u8],
    written: &[u8],
    old: &crate::ast::owned::Node,
    new: &crate::ast::owned::Node,
) -> Option<Vec<SourceEdit>> {
    let mut edits = Vec::new();
    let (Some(a), Some(b)) = (old.pos(), new.pos()) else {
        return None;
    };
    let (start, end) = (a.start(), a.end());
    let (next_start, next_end) = (b.start(), b.end());
    let before = source.get(start..end)?;
    let after = written.get(next_start..next_end)?;
    if !utf8_boundary(source, start) || !utf8_boundary(source, end) {
        return None;
    }
    for mut edit in line_edits(before, after) {
        edit.start_offset += start;
        edit.end_offset += start;
        edits.push(edit);
    }
    Some(edits)
}

fn replaces_whole_nonempty_source(edits: &[SourceEdit], source_len: usize) -> bool {
    source_len > 0
        && edits
            .iter()
            .any(|edit| edit.start_offset == 0 && edit.end_offset == source_len)
}

fn canonical_or_empty_source(source: &[u8], canonical: &[u8]) -> bool {
    source.is_empty() || source == canonical
}

/// Unique unchanged lines anchor separate byte islands. If there are no
/// anchors, a single narrowed edit is safer than quadratic sequence search.
fn line_edits(before: &[u8], after: &[u8]) -> Vec<SourceEdit> {
    if before == after {
        return Vec::new();
    }
    let left = lines(before);
    let right = lines(after);
    let mut positions = HashMap::<&[u8], (usize, usize)>::new();
    for &(start, end) in &left {
        let Some(line) = before.get(start..end) else {
            continue;
        };
        let entry = positions.entry(line).or_insert((start, 0));
        entry.1 += 1;
    }
    let mut anchors = Vec::new();
    let mut previous = 0;
    for &(start, end) in &right {
        let Some(line) = after.get(start..end) else {
            continue;
        };
        if let Some(&(old, 1)) = positions.get(line)
            && old >= previous
            && before.get(old..).is_some_and(|tail| tail.starts_with(line))
        {
            anchors.push((old, old + end - start, start, end));
            previous = old + end - start;
        }
    }
    let mut edits = Vec::new();
    let (mut a, mut b) = (0, 0);
    for (old_start, old_end, new_start, new_end) in anchors {
        if old_start > a || new_start > b {
            push_narrowed(before, after, a, old_start, b, new_start, &mut edits);
        }
        a = old_end;
        b = new_end;
    }
    if a < before.len() || b < after.len() {
        push_narrowed(before, after, a, before.len(), b, after.len(), &mut edits);
    }
    edits
}

fn lines(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (at, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            out.push((start, at + 1));
            start = at + 1;
        }
    }
    if start < bytes.len() {
        out.push((start, bytes.len()));
    }
    out
}

fn push_narrowed(
    before: &[u8],
    after: &[u8],
    mut a: usize,
    mut ae: usize,
    mut b: usize,
    mut be: usize,
    edits: &mut Vec<SourceEdit>,
) {
    while a < ae && b < be && before.get(a) == after.get(b) {
        a += 1;
        b += 1;
    }
    while a < ae && b < be && before.get(ae - 1) == after.get(be - 1) {
        ae -= 1;
        be -= 1;
    }
    while !utf8_boundary(before, a) && a > 0 {
        a -= 1;
        b -= 1;
    }
    while !utf8_boundary(before, ae) && ae < before.len() {
        ae += 1;
        be += 1;
    }
    if a != ae || b != be {
        edits.push(SourceEdit {
            start_offset: a,
            end_offset: ae,
            replacement: String::from_utf8_lossy(after.get(b..be).unwrap_or_default()).into_owned(),
        });
    }
}
