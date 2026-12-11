//! Editor reparse over the 0.2 parser: a source snapshot that takes UTF-8
//! byte edits and returns the tree a fresh [`super::parse`] gives.
//!
//! Unstable: no clause of the 0.2 tooling table (C2-T-005) specifies this
//! call, so it is outside the crate's semver promise and needs the
//! `unstable-incremental` feature.

use std::ops::Range;

use serde_json::Value;

use super::{Document, Error, Input, ParseOptions, Tree, host_identity};
use crate::ast::owned::Node;
use crate::reader::TreeError;

/// Replacement of one UTF-8 byte range in a source snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TextChange {
    /// Byte range to replace.
    pub range: Range<usize>,
    /// Replacement source text.
    pub replacement: String,
}

impl TextChange {
    /// An edit to one UTF-8 byte range of the previous snapshot.
    #[must_use]
    pub fn new(range: Range<usize>, replacement: impl Into<String>) -> Self {
        Self {
            range,
            replacement: replacement.into(),
        }
    }
}

/// Source, tree and parse state kept for a later edit.
#[derive(Debug, Clone)]
pub struct ParserSnapshot {
    source: String,
    document: Document,
    plain_paragraphs: bool,
    host_ids: bool,
}

impl ParserSnapshot {
    /// Source text represented by this snapshot.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The tree of [`Self::source`], equal to a fresh [`super::parse`] of it
    /// apart from host `id` fields carried from a prior tree (C2-A-227).
    #[must_use]
    pub fn tree(&self) -> &Document {
        &self.document
    }
}

/// Source layout, snapshot and reuse facts after parsing.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct IncrementalParse {
    /// The source layout, equal to that of [`super::parse_with_layout`].
    pub layout: super::SourceLayout,
    /// Snapshot to pass to the next [`reparse`] call; its
    /// [`ParserSnapshot::tree`] is the parsed tree.
    pub snapshot: ParserSnapshot,
    /// Changed byte ranges in the previous snapshot's coordinates. An initial
    /// parse reports the full range of its new source.
    pub changed_source: Vec<Range<usize>>,
    /// Whether unchanged nodes from the previous tree were reused.
    pub reused_previous_tree: bool,
    /// Bytes passed to the parser during this operation.
    pub parsed_source_bytes: usize,
}

impl IncrementalParse {
    /// The parsed tree, as [`ParserSnapshot::tree`].
    #[must_use]
    pub fn tree(&self) -> &Document {
        self.snapshot.tree()
    }
}

/// A change list the snapshot cannot take: `CarveOptionError` naming
/// `changes`.
fn invalid_change(message: &str) -> Error {
    Error::option("changes", message)
}

/// The tree passed through its JSON form; the engine's own trees always
/// make the trip.
fn tree_json(error: &serde_json::Error) -> Error {
    Error::Tree(TreeError::json(error.to_string()))
}

fn full_parse(source: &str) -> Result<(Document, super::SourceLayout), Error> {
    let parsed = super::parse_with_layout(source, &ParseOptions::default())?;
    Ok((parsed.tree.into_document(), parsed.layout))
}

fn layout_of(source: &str, document: &Document) -> Result<super::SourceLayout, Error> {
    let value = tree_value(document)?;
    Ok(super::SourceLayout::built(super::layout::build_from(
        source,
        &value,
        Input::Text(source),
    )))
}

/// Parses a source string and creates a snapshot for later edits.
///
/// # Errors
///
/// A source longer than the tree positions can count.
pub fn parse_snapshot(source: &str) -> Result<IncrementalParse, Error> {
    let (document, layout) = full_parse(source)?;
    let plain_paragraphs = reusable_paragraphs(source, &document);
    Ok(IncrementalParse {
        layout,
        snapshot: ParserSnapshot {
            source: source.to_owned(),
            document,
            plain_paragraphs,
            host_ids: false,
        },
        changed_source: std::iter::once(0..source.len()).collect(),
        reused_previous_tree: false,
        parsed_source_bytes: source.len(),
    })
}

/// Starts an editor parse with a validated prior tree for the same source.
/// Host supplied core `id` fields survive at matching node paths, and
/// later [`reparse`] calls carry them through uniquely matched nodes
/// (C2-A-227).
///
/// # Errors
///
/// As [`parse_snapshot`].
pub fn parse_snapshot_with_prior_tree(
    source: &str,
    prior_tree: &Tree,
) -> Result<IncrementalParse, Error> {
    let mut result = parse_snapshot(source)?;
    let prior = tree_value(prior_tree.document())?;
    let mut fresh = tree_value(result.tree())?;
    host_identity::carry(&prior, &mut fresh, &[], source, source, true);
    let document = document_from_value(fresh)?;
    result.snapshot.host_ids = has_host_identity(&document);
    result.snapshot.document = document;
    Ok(result)
}

fn document_from_value(mut value: Value) -> Result<Document, Error> {
    value.as_object_mut().map(|fields| fields.remove("type"));
    crate::ast::owned::from_value(value).map_err(|error| tree_json(&error))
}

fn has_host_identity(document: &Document) -> bool {
    document.id.is_some() || document.children.iter().any(node_has_id)
}

fn node_has_id(node: &Node) -> bool {
    let mut found = node.id().is_some();
    if !found {
        node.for_each_child(&mut |child| found |= node_has_id(child));
    }
    found
}

fn carry_host_identity(
    old: &Document,
    new: &Document,
    changes: &[TextChange],
    before: &str,
    after: &str,
) -> Result<Document, Error> {
    let old = tree_value(old)?;
    let mut fresh = tree_value(new)?;
    host_identity::carry(&old, &mut fresh, changes, before, after, false);
    document_from_value(fresh)
}

/// The changes sorted by start, checked against the source.
fn ordered_changes(source: &str, changes: &[TextChange]) -> Result<Vec<TextChange>, Error> {
    let mut ordered = changes.to_vec();
    ordered.sort_by_key(|change| change.range.start);
    // The last change's error first, as in 0.1.
    for change in ordered.iter().rev() {
        if change.range.start > change.range.end || change.range.end > source.len() {
            return Err(invalid_change("text change is out of bounds"));
        }
        if !source.is_char_boundary(change.range.start)
            || !source.is_char_boundary(change.range.end)
        {
            return Err(invalid_change("text change splits a UTF-8 code point"));
        }
    }
    if ordered
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a.range.end > b.range.start))
    {
        return Err(invalid_change("text changes overlap"));
    }
    Ok(ordered)
}

fn applied(source: &str, ordered: &[TextChange]) -> String {
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0;
    for change in ordered {
        out.push_str(source.get(cursor..change.range.start).unwrap_or(""));
        out.push_str(&change.replacement);
        cursor = change.range.end;
    }
    out.push_str(source.get(cursor..).unwrap_or(""));
    out
}

/// Applies text changes to a snapshot and parses the resulting source. The
/// snapshot is left as it was, so a refused change list loses no state.
///
/// # Errors
///
/// `CarveOptionError` naming `changes` for overlapping changes or a range
/// out of bounds or splitting a UTF-8 code point; a result the parser
/// refuses.
pub fn reparse(
    snapshot: &ParserSnapshot,
    changes: &[TextChange],
) -> Result<IncrementalParse, Error> {
    let old_source = snapshot.source.as_str();
    let ordered = ordered_changes(old_source, changes)?;
    let source = applied(old_source, &ordered);
    let old_blocks = snapshot.document.children.len();
    let mut attempted_bytes = 0;
    let incremental = if !snapshot.plain_paragraphs {
        None
    } else if ordered.is_empty() {
        Some((snapshot.document.clone(), 0))
    } else {
        paragraph_splice(
            &snapshot.document,
            old_source,
            &ordered,
            &mut attempted_bytes,
        )
        .map(|splice| apply_splice(snapshot.document.clone(), splice))
    };
    let reused_previous_tree = incremental.is_some() && (ordered.is_empty() || old_blocks > 1);
    let (mut document, layout, parsed_source_bytes) = if let Some((document, bytes)) = incremental {
        let layout = layout_of(&source, &document)?;
        (document, layout, bytes)
    } else {
        let (document, layout) = full_parse(&source)?;
        (document, layout, source.len() + attempted_bytes)
    };
    if snapshot.host_ids {
        document =
            carry_host_identity(&snapshot.document, &document, &ordered, old_source, &source)?;
    }
    let host_ids = snapshot.host_ids && has_host_identity(&document);
    let plain_paragraphs = reusable_paragraphs(&source, &document);
    Ok(IncrementalParse {
        layout,
        snapshot: ParserSnapshot {
            source,
            document,
            plain_paragraphs,
            host_ids,
        },
        changed_source: ordered.into_iter().map(|change| change.range).collect(),
        reused_previous_tree,
        parsed_source_bytes,
    })
}

fn literal_paragraph_text(source: &str) -> bool {
    static PATTERN: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
    PATTERN
        .get_or_init(|| regex::Regex::new(r"\A[\pL\pN\pM .,!?\n]*\z").ok())
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(source))
}

/// A document of one-line plain paragraphs, whose paragraphs a parse of
/// their own text reproduces.
fn reusable_paragraphs(source: &str, document: &Document) -> bool {
    literal_paragraph_text(source)
        && !document.children.is_empty()
        && document.children.iter().all(|block| match block {
            Node::Paragraph(paragraph) => {
                paragraph.attrs.is_none()
                    && paragraph
                        .pos
                        .as_ref()
                        .is_some_and(|pos| pos.start_line == pos.end_line && pos.start_column == 1)
                    && paragraph
                        .children
                        .iter()
                        .all(|inline| matches!(inline, Node::Text(text) if text.pos.is_some()))
            }
            _ => false,
        })
}

fn shift_paragraph(block: &mut Node, offset: i64, lines: u32) {
    let shift = |position: &mut Option<crate::ast::owned::Pos>| {
        if let Some(pos) = position {
            let moved = |at: u32| u32::try_from(i64::from(at) + offset).unwrap_or(at);
            pos.start_offset = moved(pos.start_offset);
            pos.end_offset = moved(pos.end_offset);
            pos.start_line += lines;
            pos.end_line += lines;
        }
    };
    if let Node::Paragraph(paragraph) = block {
        shift(&mut paragraph.pos);
        for inline in &mut paragraph.children {
            if let Node::Text(text) = inline {
                shift(&mut text.pos);
            }
        }
    }
}

/// The edited paragraph of a single edit inside one plain paragraph, parsed
/// on its own, and how to put it in place.
struct Splice {
    index: usize,
    edited: Node,
    delta: i64,
    length: usize,
    parsed: usize,
}

fn paragraph_splice(
    document: &Document,
    source: &str,
    changes: &[TextChange],
    attempted_bytes: &mut usize,
) -> Option<Splice> {
    let [change] = changes else { return None };
    if !literal_paragraph_text(&change.replacement) || change.replacement.contains('\n') {
        return None;
    }
    for (index, block) in document.children.iter().enumerate() {
        let Node::Paragraph(paragraph) = block else {
            return None;
        };
        let pos = paragraph.pos.as_ref()?;
        let (start, end) = (pos.start_offset as usize, pos.end_offset as usize);
        if change.range.start < start || change.range.end > end {
            continue;
        }
        let fragment = edited_fragment(source, start..end, change)?;
        *attempted_bytes = fragment.len();
        let mut replacement = super::parse(fragment.as_str(), &ParseOptions::default())
            .ok()?
            .into_document();
        if replacement.children.len() != 1 || !reusable_paragraphs(&fragment, &replacement) {
            return None;
        }
        let mut edited = replacement.children.pop()?;
        shift_paragraph(&mut edited, i64::from(pos.start_offset), pos.start_line - 1);
        return Some(Splice {
            index,
            edited,
            delta: i64::try_from(fragment.len()).ok()? - i64::from(pos.end_offset)
                + i64::from(pos.start_offset),
            length: source.len() - change.range.len() + change.replacement.len(),
            parsed: fragment.len(),
        });
    }
    None
}

/// The paragraph's text after the edit, when it can still stand alone.
fn edited_fragment(source: &str, paragraph: Range<usize>, change: &TextChange) -> Option<String> {
    let mut fragment = source.get(paragraph.clone())?.to_owned();
    fragment.replace_range(
        change.range.start - paragraph.start..change.range.end - paragraph.start,
        &change.replacement,
    );
    (!fragment.is_empty() && !fragment.starts_with(' ') && !fragment.ends_with(' '))
        .then_some(fragment)
}

fn apply_splice(mut document: Document, splice: Splice) -> (Document, usize) {
    let Splice {
        index,
        edited,
        delta,
        length,
        parsed,
    } = splice;
    if let Some(block) = document.children.get_mut(index) {
        *block = edited;
    }
    for block in document.children.iter_mut().skip(index + 1) {
        shift_paragraph(block, delta, 0);
    }
    document.src_byte_length = i64::try_from(length).ok();
    (document, parsed)
}

fn tree_value(document: &Document) -> Result<Value, Error> {
    let mut value = crate::ast::owned::to_value(document).map_err(|error| tree_json(&error))?;
    if let Some(map) = value.as_object_mut() {
        map.insert("type".into(), "document".into());
    }
    Ok(value)
}
