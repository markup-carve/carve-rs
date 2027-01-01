//! Source and tree records consumed by the pinned 0.2 lint model, borrowed from the parse and the line model.
#![allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]

use super::data_runtime::{F, LookupIndex, LookupKey, LookupOver, Seg, Val};
use super::{Holder, Range, lines::Line};
use crate::source::Source;
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

mod inline_scan;
mod template;

pub(super) type GuardedKey = (usize, LookupKey, Vec<LookupKey>);
pub(super) type GuardedMatches = std::rc::Rc<[(usize, u32)]>;

fn text_at(source: &str, from: usize, to: usize) -> &str {
    source
        .get(from.min(source.len())..to.min(source.len()))
        .unwrap_or("")
}

fn trim_end(text: &str) -> &str {
    text.trim_end_matches([' ', '\t'])
}

pub(super) fn quoted_start_pub(text: &str, marks: usize) -> usize {
    quoted_start(text, marks)
}

/// The end of up to `marks` quote marks, each with the blanks before it and one blank after it: the
/// prefix that C2-B-027 leaves outside a span that crosses into the line.
pub(super) fn quote_prefix_end(text: &str, marks: usize) -> usize {
    let bytes = text.as_bytes();
    let blank = |at: usize| bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t'));
    let mut at = 0;
    for _ in 0..marks {
        while blank(at) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'>') {
            break;
        }
        at += 1;
        if blank(at) {
            at += 1;
        }
    }
    at
}

pub(super) fn quoted_start(text: &str, marks: usize) -> usize {
    let bytes = text.as_bytes();
    let mut at = 0;
    while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        at += 1;
    }
    for _ in 0..marks {
        if bytes.get(at) != Some(&b'>') || bytes.get(at + 1).is_some_and(|b| *b != b' ') {
            break;
        }
        at += 1;
        if bytes.get(at) == Some(&b' ') {
            at += 1;
        }
        while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            at += 1;
        }
    }
    at
}

fn quote_marks(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut marks = 0;
    loop {
        while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'>')
            || !bytes.get(at + 1).is_none_or(|b| *b == b' ' || *b == b'\t')
        {
            break;
        }
        marks += 1;
        at += 1;
    }
    marks
}

fn quote_marks_space(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut marks = 0;
    loop {
        while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'>') || bytes.get(at + 1) != Some(&b' ') {
            break;
        }
        marks += 1;
        at += 1;
    }
    marks
}

fn shape_heading(body: &str) -> bool {
    let bytes = body.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    let run = bytes.iter().take_while(|b| **b == first).count();
    matches!(first, b'#' | b'=') && run <= 6 && run > 0 && bytes.get(run) == Some(&b' ')
}

fn shape_attribute(body: &str) -> bool {
    body.starts_with('{')
        && crate::attr::parse_glued(body, 0)
            .is_some_and(|(block, end)| !block.empty && end == body.len())
}

fn shape_quote(body: &str) -> bool {
    body.starts_with('>') && (body.len() == 1 || body.as_bytes().get(1) == Some(&b' '))
}

fn shape_div_bare_run(body: &str) -> bool {
    body.starts_with(":::") && trim_end(body).bytes().all(|b| b == b':')
}

fn shape_bullet(body: &str) -> bool {
    body.starts_with(['-', '*']) && body.get(1..2) == Some(" ")
}

fn shape_ordered(body: &str) -> bool {
    body.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && body
            .find(['.', ')'])
            .is_some_and(|at| body.get(at + 1..at + 2) == Some(" "))
}

/// The line shapes in the order the first that fits names the line; a line no shape fits is `text`.
type ShapeTest = fn(&str) -> bool;

const SHAPES: [(&str, ShapeTest); 20] = [
    ("blank", str::is_empty),
    ("heading", shape_heading),
    ("quote", shape_quote),
    ("comment_block_opener", |b| b.starts_with("%%%")),
    ("comment_only", |b| b.starts_with("%%")),
    ("caption", |b| b.starts_with("^ ")),
    ("include", |b| b.starts_with("{{") && b.ends_with("}}")),
    ("attribute_line", shape_attribute),
    ("div_bare_run", shape_div_bare_run),
    ("div_opener", |b| b.starts_with(":::")),
    ("term", |b| b.starts_with(":: ")),
    ("description", |b| b.starts_with(": ")),
    ("table_row", |b| b.starts_with('|') && b.ends_with('|')),
    ("code_fence_opener", |b| b.starts_with("```")),
    ("thematic_break", |b| {
        b.starts_with("---") || b.starts_with("***") || b.starts_with("___")
    }),
    ("footnote_definition", |b| {
        b.starts_with("[^") && b.contains("]:")
    }),
    ("link_definition", |b| {
        b.starts_with('[') && b.contains("]:")
    }),
    ("bullet", shape_bullet),
    ("ordered", shape_ordered),
    ("text", |_| true),
];

fn shape(body: &str) -> &'static str {
    SHAPES
        .iter()
        .find(|(_, fits)| fits(body))
        .map_or("text", |(name, _)| *name)
}

/// The owner facts of a block: its content column, marker column and start line.
#[derive(Clone, Copy)]
struct OwnerColumns {
    content: usize,
    marker: Option<usize>,
    start_line: usize,
}

fn column_of(source: &Source<'_>, at: usize, quotes: usize) -> usize {
    let (start, _) = source.line_range(source.line_of(at));
    let prefix = source.slice(start, at);
    let mut chars = prefix.chars().peekable();
    let mut column: usize = 0;
    let mut origin: usize = 0;
    for _ in 0..quotes {
        while let Some(ch) = chars.peek().copied() {
            if ch != ' ' && ch != '\t' {
                break;
            }
            column = if ch == '\t' {
                column + 4 - column % 4
            } else {
                column + 1
            };
            chars.next();
        }
        if chars.peek() != Some(&'>') {
            break;
        }
        chars.next();
        column += 1;
        if chars.peek() == Some(&' ') {
            chars.next();
            column += 1;
        }
        origin = column;
    }
    for ch in chars {
        column = if ch == '\t' {
            column + 4 - column % 4
        } else if ch == '\u{feff}' && column == 0 {
            column
        } else {
            column + 1
        };
    }
    column.saturating_sub(origin)
}

/// Past the attribute lines of a block and the comment-only lines between them and the opener (C2-B-137).
pub(super) fn opener_start(source: &str, mut at: usize, marks: usize) -> usize {
    let comment = |s: &str| s.starts_with("%%") && !s.starts_with("%%%");
    while source
        .get(at..)
        .is_some_and(|s| s.starts_with('{') || comment(s))
    {
        let Some(end) = source.get(at..).and_then(|s| s.find('\n')) else {
            break;
        };
        at += end + 1;
        while source
            .as_bytes()
            .get(at)
            .is_some_and(|b| matches!(b, b' ' | b'\t'))
        {
            at += 1;
        }
        for _ in 0..marks {
            if source.as_bytes().get(at) != Some(&b'>') {
                break;
            }
            at += 1;
            while source
                .as_bytes()
                .get(at)
                .is_some_and(|b| matches!(b, b' ' | b'\t'))
            {
                at += 1;
            }
        }
    }
    at
}

fn block_opener_text<'a>(source: &'a str, opener: usize, kind: &str, opener_rule: bool) -> &'a str {
    if !opener_rule && !matches!(kind, "directive" | "list") {
        return "";
    }
    // C2-B-010: lines strips a paired CRLF and preserves a lone CR.
    let line = source.get(opener..).and_then(|text| text.lines().next());
    let text = trim_end(line.unwrap_or_default());
    // Placement rules read the same metadata as with an attribute line above.
    if text.starts_with(":::")
        && let Some((_, info)) =
            crate::block::shapes::div_opener(&crate::block::line::Cursor::new(text, 0))
        && let Some(start) = info.attrs_start
    {
        return trim_end(text.get(..start).unwrap_or(text));
    }
    text
}

/// Whether a holder of this type is a block quote, and whether it holds inline nodes.
fn holder_flags(kind: &str) -> (bool, bool) {
    match kind {
        "block_quote" => (true, false),
        "paragraph" | "caption" | "definition_term" | "heading" | "line" | "leaf_extension"
        | "cell_paragraph" | "code_block" | "raw_block" | "frontmatter" | "comment" | "include"
        | "snippet_definition" => (false, true),
        _ => (false, false),
    }
}
fn text_leaf(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph" | "caption" | "definition_term" | "heading" | "line" | "table_cell"
    )
}
/// An inline record's `leaf`: a cell's inline content sits in its `cell_paragraph`, as carve-js reads it.
fn inline_leaf_kind(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "caption"
            | "definition_term"
            | "heading"
            | "line"
            | "cell_paragraph"
            | "leaf_extension"
            | "snippet_definition"
    )
}
fn line_leaf(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "caption"
            | "definition_term"
            | "heading"
            | "line"
            | "table_cell"
            | "table_row"
            | "code_block"
            | "raw_block"
            | "frontmatter"
            | "comment"
    )
}
fn inline_kind(kind: &str) -> bool {
    matches!(
        kind,
        "text"
            | "image"
            | "emphasis"
            | "strong"
            | "highlight"
            | "strike"
            | "underline"
            | "link"
            | "raw_inline"
            | "code"
            | "literal_inline"
            | "math"
            | "span"
            | "subscript"
            | "superscript"
            | "autolink"
            | "reference"
            | "footnote_ref"
            | "citation"
            | "wikilink"
            | "xref"
            | "smart_punctuation"
            | "mention"
            | "tag"
    )
}
fn opener_rule_kind(kind: &str) -> bool {
    matches!(
        kind,
        "admonition"
            | "block_quote"
            | "code_block"
            | "definition_term"
            | "directive"
            | "div"
            | "figure_group"
            | "heading"
            | "line_block"
            | "raw_block"
            | "table"
            | "thematic_break"
    )
}

fn verbatim(kind: &str) -> bool {
    matches!(
        kind,
        "code_block" | "raw_block" | "frontmatter" | "comment_block"
    )
}

/// An open colon container on a line: the values of an `open_colon` item.
pub(super) struct Colon {
    from: usize,
    end: usize,
    closed: bool,
    /// A later bare run closed this container first, so it is the run's own closer (carve#6974).
    own_closed: bool,
    owner: Option<u32>,
    width: usize,
    line: usize,
    column: usize,
    kind: &'static str,
}

/// One source line of the line model (C2-W-139).
pub(super) struct LineRec<'a> {
    pub start: usize,
    end: usize,
    pub text: &'a str,
    body: &'a str,
    body_start: usize,
    leaf: Option<u32>,
    pub leaf_kind: &'a str,
    quote_depth: usize,
    quote_marks: usize,
    attached: bool,
    closes: bool,
    own_closer: bool,
    colons: (u32, u32),
}

impl<'a> LineRec<'a> {
    pub fn body(&self) -> &'a str {
        self.body
    }

    pub fn quote_depth(&self) -> usize {
        self.quote_depth
    }
}

/// A block record for a node a block rule can select; the fields that scan the source are read on demand.
pub(super) struct BlockRec<'a> {
    pub range: u32,
    pub kind: &'a str,
    pub line_index: usize,
    last_line_index: usize,
    quotes: usize,
    opener_rule: bool,
    opener_start: usize,
    column: OnceCell<usize>,
    mark_column: OnceCell<usize>,
    parent: Option<u32>,
    owner: Option<u32>,
    item_owner: Option<u32>,
}

/// An inline record for a node an inline rule can select.
pub(super) struct InlineRec<'a> {
    pub range: u32,
    pub kind: &'a str,
    pub line_index: usize,
    start: usize,
    end: usize,
    text: &'a str,
    leaf: &'a str,
    parent: &'a str,
}

impl InlineRec<'_> {
    pub fn first_byte(&self) -> Option<u8> {
        self.text.as_bytes().first().copied()
    }

    pub fn text(&self) -> &str {
        self.text
    }

    pub fn edges(&self, source: &str) -> (Option<char>, Option<char>) {
        (
            source
                .get(..self.start)
                .and_then(|part| part.chars().next_back()),
            source.get(self.end..).and_then(|part| part.chars().next()),
        )
    }
}

/// The record a rule runs over.
pub(super) enum Subject<'r, 'a> {
    Line(usize),
    Block(&'r BlockRec<'a>),
    Inline(&'r InlineRec<'a>),
    /// An attribute record, by index into the attribute table.
    Attribute(u32),
}

/// What a block or inline node is to the records: the node classes of C2-W-139.
pub(super) enum Node<'a> {
    Block(BlockRec<'a>),
    Inline(InlineRec<'a>),
    Skip,
}

pub(super) struct Records<'a> {
    pub(super) source: &'a str,
    positions: &'a Source<'a>,
    pub ranges: &'a [Range<'a>],
    pub(super) holders: &'a [Holder],
    root: Option<u32>,
    pub lines: Vec<LineRec<'a>>,
    colons: Vec<Colon>,
    line_colons: Vec<u32>,
    holder_quotes: Vec<usize>,
    holder_inline: Vec<bool>,
    owners: Vec<OnceCell<OwnerColumns>>,
    /// The tree node of each range, read in place (C2-W-140).
    nodes: &'a dyn NodeTree,
    /// The lookup indexes of this call, by site.
    lookups: RefCell<Vec<Option<LookupIndex>>>,
    /// Guarded candidates for one lookup key and its current rule context.
    guarded: RefCell<HashMap<GuardedKey, GuardedMatches>>,
    /// The attribute records of this call (C2-W-148).
    pub attributes: super::data_attrs::Table,
    tree: TreeFacts<'a>,
    extensions: Vec<String>,
    layout: OnceCell<Layout>,
    tables: OnceCell<TableLines>,
    /// The range a finding on each line names (C2-W-157), built for the first such finding.
    line_nodes: OnceCell<Vec<Option<u32>>>,
    bracket_ends: OnceCell<Vec<Vec<usize>>>,
    attribute_masks: OnceCell<Vec<Vec<(usize, usize)>>>,
    template_masks: OnceCell<HashMap<u32, Vec<usize>>>,
    glob_slashes: OnceCell<std::collections::HashSet<u32>>,
    /// The block and inline records by kind, read once for every lookup site.
    lookup_kinds: [OnceCell<LookupKinds>; 2],
    /// The source format of each table read so far, by range.
    formats: RefCell<Vec<Option<&'static str>>>,
    /// The marker and content columns of each item read so far, by range.
    columns: RefCell<Vec<Option<Columns>>>,
    /// The rows before each node among its siblings, counted so far, by range.
    rows: RefCell<Vec<Option<usize>>>,
}

/// The block or inline records a lookup can read, grouped by kind in range order, so a site's
/// type filter compares each kind once instead of once per record. `kinds` holds the first range
/// of each kind.
#[derive(Default)]
struct LookupKinds {
    kinds: Vec<u32>,
    records: Vec<Vec<u32>>,
}

/// The marker and content columns of an item.
type Columns = (Option<usize>, Option<usize>);

/// The value of `slot` in a per-range cache, made on first read.
fn memo<T: Copy>(
    cache: &RefCell<Vec<Option<T>>>,
    slot: u32,
    len: usize,
    make: impl FnOnce() -> T,
) -> std::cell::RefMut<'_, T> {
    let mut cache = cache.borrow_mut();
    if cache.len() < len {
        cache.resize(len, None);
    }
    std::cell::RefMut::map(cache, |cache| cache[slot as usize].get_or_insert_with(make))
}

/// One step into a tree node: a key of an object or an index of a list.
#[derive(Clone, Copy, Debug)]
pub(super) enum Step {
    Key(&'static str),
    Index(usize),
}

/// What a step into a tree node finds: a scalar, or a list or an object by its handle.
pub(super) enum Leaf<'s> {
    Absent,
    Str(&'s str),
    Num(i64),
    Bool(bool),
    /// A list or an object, by its handle.
    Node(u32),
}

/// The tree node of each range, read in place through handles, so a rule converts nothing it reads.
pub(super) trait NodeTree {
    /// The handle of the node of a range.
    fn root(&self, range: u32) -> Option<u32>;
    /// What a key or an item of the value of a handle holds.
    fn step(&self, node: u32, step: Step) -> Leaf<'_>;
    /// The length of the list of a handle; none for anything else.
    fn len(&self, node: u32) -> Option<usize>;
}

/// An id record (C2-W-150).
struct IdRec<'a> {
    id: Cow<'a, str>,
    owner: &'a str,
    start: usize,
    heading_text: Option<String>,
    rendered: bool,
    xref: bool,
}

fn push_id<'a>(ids: &mut Vec<IdRec<'a>>, seen: &mut HashMap<String, usize>, record: IdRec<'a>) {
    if let Some(&at) = seen.get(record.id.as_ref()) {
        ids[at].rendered |= record.rendered;
        ids[at].xref |= record.xref;
        if ids[at].heading_text.is_none() {
            ids[at].heading_text = record.heading_text;
        }
    } else {
        seen.insert(record.id.to_string(), ids.len());
        ids.push(record);
    }
}

fn append_plain_leaf(child: crate::view::V<'_>, out: &mut String) -> bool {
    match child.ty().as_str() {
        Some("soft_break" | "hard_break") => out.push(' '),
        Some("non_breaking_space") => out.push('\u{a0}'),
        Some("image") => out.push_str(child.at("alt").as_str().unwrap_or("")),
        Some("autolink") => out.push_str(
            child
                .at("text")
                .as_str()
                .or_else(|| child.at("href").as_str())
                .unwrap_or(""),
        ),
        Some("abbreviation") => out.push_str(child.at("key").as_str().unwrap_or("")),
        Some("smart_punctuation") => {
            out.push_str(child.at("glyph").as_str().unwrap_or(""));
        }
        Some("mention") => {
            out.push('@');
            out.push_str(child.at("target").as_str().unwrap_or(""));
        }
        Some("tag") => {
            out.push('#');
            out.push_str(child.at("name").as_str().unwrap_or(""));
        }
        Some("caption_number") => {
            if let Some(number) = child.at("n").as_u64() {
                out.push_str(&number.to_string());
            }
        }
        Some("text" | "code" | "literal_inline" | "math") => {
            out.push_str(child.at("value").as_str().unwrap_or(""));
        }
        Some(
            "footnote_ref" | "inline_footnote" | "xref" | "raw_inline" | "critic_comment"
            | "comment" | "citation_group",
        ) => {}
        _ => return false,
    }
    true
}

/// Retained source slots preserve nested extension names that fallback spans lose.
pub(super) fn authored_inlines(
    node: crate::view::V<'_>,
) -> Option<(&'static str, crate::view::Arr<'_>)> {
    use crate::view::V;
    if let V::Node(n @ crate::ast::Node::InlineExtension(x)) = node {
        let slot = match x.name {
            "carve.indexTerm" => Some(("term", "slots/term")),
            "carve.term" => Some(("text", "slots/text")),
            "carve.colorSwatch" => Some(("value", "slots/value")),
            _ => None,
        };
        if let Some((key, path)) = slot
            && let Some(items) = node.at("slots").at(key).as_array()
        {
            return Some((path, items));
        }
        if x.name.contains('.') && !crate::resolve::view::rendered(n) {
            return Some(("fallback", label_children(node)?));
        }
    }
    Some(("children", node.at("children").as_array()?))
}

/// The plain label and the image exclusion read the same visible content.
pub(super) fn label_children(node: crate::view::V<'_>) -> Option<crate::view::Arr<'_>> {
    use crate::view::V;
    match node {
        V::Node(n @ crate::ast::Node::InlineExtension(_)) => {
            V::Nodes(crate::resolve::order::slot_lists(n)[1]).as_array()
        }
        _ => node.at("children").as_array(),
    }
}

/// C2-I-084: the text a reference label is compared with. The display text
/// of an extension that keeps no children is not part of it.
fn lookup_text(heading: crate::view::V<'_>) -> String {
    match heading {
        crate::view::V::Node(crate::ast::Node::Heading(h)) => {
            crate::resolve::plain::text_of(h.children)
        }
        _ => plain_children(heading),
    }
}

pub(super) fn plain_children(node: crate::view::V<'_>) -> String {
    let mut out = String::new();
    let mut pending = Vec::new();
    if let Some(children) = label_children(node) {
        pending.extend(children.iter().rev());
    }
    while let Some(child) = pending.pop() {
        if !append_plain_leaf(child, &mut out)
            && let Some(children) = label_children(child)
        {
            pending.extend(children.iter().rev());
        }
    }
    out
}

pub(super) fn numbered_caption(node: crate::view::V<'_>) -> bool {
    node.at("caption")
        .at("children")
        .as_array()
        .is_some_and(|children| {
            children.iter().any(|paragraph| {
                paragraph.at("children").as_array().is_some_and(|inlines| {
                    inlines.iter().any(|inline| inline.ty() == "caption_number")
                })
            })
        })
}

/// What the records read from the tree beyond the ranges: the id records, the links and images with a key,
/// and the document for the source layout.
#[derive(Default)]
pub(super) struct TreeFacts<'a> {
    ids: Vec<IdRec<'a>>,
    keyed: std::collections::HashSet<u32>,
    document: Option<Box<dyn Fn() -> serde_json::Value + 'a>>,
}

fn generated_admonition_ids(
    ranges: &[Range<'_>],
    values: &[crate::view::V<'_>],
    taken: &mut crate::resolve::slug::Taken,
    collisions: bool,
) -> HashMap<usize, String> {
    let has_notes = ranges
        .iter()
        .any(|range| matches!(range.kind, "footnote_ref" | "inline_footnote"));
    let placing = has_notes
        .then(|| {
            ranges.iter().zip(values).position(|(range, value)| {
                range.holder.is_none()
                    && range.kind == "directive"
                    && value.at("kind") == "footnotes"
            })
        })
        .flatten();
    let mut ids = HashMap::new();
    let mut owners = std::collections::HashSet::new();
    let mut n = 0;
    for (at, (range, value)) in ranges.iter().zip(values).enumerate() {
        let titled = value.get("title").is_some()
            && (range.kind == "admonition" && !super::nodes::has_authored_name(*value)
                || range.kind == "directive" && placing == Some(at));
        // The claim and its fallback share a single authored heading.
        if titled && owners.insert((range.start, range.end)) {
            n += 1;
            let base = format!("adm-{n}");
            ids.insert(
                at,
                if collisions {
                    taken.unique(&base)
                } else {
                    base
                },
            );
        }
    }
    ids
}

include!("data_model_parts/ids.rs");
include!("data_model_parts/records_core.rs");
include!("data_model_parts/records_fields.rs");
include!("data_model_parts/records_lines.rs");
