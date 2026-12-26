//! The tree as the writer reads it: JSON values of the owned 2.0 tree, with
//! node identity by address, the slots of `data/node-slots.json` and the tree
//! equality of C2-A-161 (positions and the results of `data/ast-results.json`
//! are not compared).

use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, JsonTree, V};
use serde_json::Value;
use std::borrow::Cow;
use std::sync::OnceLock;

#[path = "node_basic.rs"]
mod basic;
pub use basic::{children, id, is, kind, same_type, ty, written_inlines};
#[path = "node_access.rs"]
mod access;
pub use access::{list, s, text};

/// C2-B-024: a line's trailing lazy comments are written on separate lines.
pub(super) fn line_inlines(kids: Arr<'_>) -> Arr<'_> {
    let lazy = kids
        .iter()
        .rev()
        .take_while(|l| kind(l) == NodeKind::Comment && s(l, "form") == Some("line"))
        .count();
    kids.slice(0, kids.len() - lazy).unwrap_or_else(Arr::empty)
}

#[path = "node_fields.rs"]
mod fields;
#[path = "node_lists.rs"]
mod lists;
#[path = "node_scalars.rs"]
mod scalars;
pub use fields::{has, marker, marker_start, task, task_mark, width};

pub type N<'t> = V<'t>;

pub fn flag<'t>(n: impl Into<V<'t>>, field: &str) -> bool {
    let n: V<'t> = n.into();
    if let V::Node(node) = n
        && let Some(value) = scalars::boolean(node, field)
    {
        return value;
    }
    n.get(field).and_then(V::as_bool).unwrap_or(false)
}

pub fn int<'t>(n: impl Into<V<'t>>, field: &str) -> Option<i64> {
    let n: V<'t> = n.into();
    if let V::Node(node) = n
        && let Some(value) = scalars::integer(node, field)
    {
        return Some(value);
    }
    if let V::Marker(marker) = n
        && field == "start"
    {
        return marker.start;
    }
    n.get(field).and_then(V::as_i64)
}

pub fn caption<'t>(n: impl Into<V<'t>>) -> Option<V<'t>> {
    let n: V<'t> = n.into();
    if let V::Node(node) = n {
        use crate::ast::Node;
        return match node {
            Node::Paragraph(n) => n.caption.as_deref().map(V::Node),
            Node::BlockQuote(n) => n.caption.as_deref().map(V::Node),
            Node::CodeBlock(n) => n.caption.as_deref().map(V::Node),
            Node::FigureGroup(n) => n.caption.as_deref().map(V::Node),
            Node::Include(n) => n.caption.as_deref().map(V::Node),
            Node::Table(n) => n.caption.as_deref().map(V::Node),
            _ => None,
        };
    }
    n.get("caption").filter(|c| c.is_object())
}

pub fn title<'t>(n: impl Into<V<'t>>) -> Option<Arr<'t>> {
    let n: V<'t> = n.into();
    list(n, "title")
}

/// The inline title and the caption of `n`, text written outside `children`. The title of a code block is no inline
/// content (C2-B-120).
pub fn outer_text<'t>(n: impl Into<V<'t>>) -> (Option<Arr<'t>>, Option<V<'t>>) {
    let n: V<'t> = n.into();
    match kind(n) {
        NodeKind::Div | NodeKind::Admonition | NodeKind::Directive => (title(n), None),
        NodeKind::Paragraph
        | NodeKind::BlockQuote
        | NodeKind::CodeBlock
        | NodeKind::FigureGroup
        | NodeKind::Include
        | NodeKind::Table => (None, caption(n)),
        _ => (None, None),
    }
}

pub fn is_break(n: Option<V<'_>>) -> bool {
    n.is_some_and(|n| matches!(kind(n), NodeKind::SoftBreak | NodeKind::HardBreak))
}

pub fn attrs<'t>(n: impl Into<V<'t>>) -> Option<V<'t>> {
    let n: V<'t> = n.into();
    match n {
        V::Doc(doc) => return doc.attrs.map(V::Attrs),
        V::Node(node) => return node.attrs().map(V::Attrs),
        _ => {}
    }
    n.get("attrs").filter(|a| a.is_object())
}

pub fn classes<'t>(n: impl Into<V<'t>>) -> Vec<&'t str> {
    let n: V<'t> = n.into();
    if let Some(V::Attrs(attrs)) = attrs(n) {
        return attrs.classes.to_vec();
    }
    attrs(n)
        .and_then(|a| a.get("classes"))
        .and_then(V::as_array)
        .map(|c| c.iter().filter_map(V::as_str).collect())
        .unwrap_or_default()
}

pub fn key_values<'t>(n: impl Into<V<'t>>) -> Vec<(&'t str, &'t str)> {
    let n: V<'t> = n.into();
    if let Some(V::Attrs(attrs)) = attrs(n) {
        return attrs.key_values.to_vec();
    }
    attrs(n)
        .and_then(|a| a.get("keyValues"))
        .and_then(V::as_array)
        .map(|kv| {
            kv.iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    Some((p.first()?.as_str()?, p.get(1)?.as_str()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A start and an end byte of a node, from `pos`.
pub fn span<'t>(n: impl Into<V<'t>>) -> Option<(usize, usize)> {
    let n: V<'t> = n.into();
    n.offsets()
}

pub fn pos_field<'t>(n: impl Into<V<'t>>, field: &str) -> Option<i64> {
    let n: V<'t> = n.into();
    n.pos()?.get(field)?.as_i64()
}

/// `serde_json::Value::pointer` on the view: RFC 6901, `~1` and `~0` unescaped, no leading zero in an index.
pub fn pointer<'t>(n: V<'t>, path: &str) -> Option<V<'t>> {
    let (mut at, mut rest) = (n, path);
    while !rest.is_empty() {
        (at, rest) = pointer_step(at, rest)?;
    }
    Some(at)
}

/// The value at the first segment of `path`, and the path left below it.
fn pointer_step<'t, 'p>(at: V<'t>, path: &'p str) -> Option<(V<'t>, &'p str)> {
    let (raw, rest) = pointer_segment(path)?;
    // A typed children field is always a node list. Walk both
    // segments directly, including in a deeply nested loss path.
    if raw == "children"
        && matches!(at, V::Doc(_) | V::Node(_))
        && let Some((index, rest)) = pointer_segment(rest)
    {
        return Some((children(at).get(pointer_index(index)?)?, rest));
    }
    let next = if let Some(items) = at.as_array() {
        items.get(pointer_index(raw)?)
    } else if raw.contains('~') {
        at.get(&raw.replace("~1", "/").replace("~0", "~"))
    } else {
        at.get(raw)
    };
    Some((next?, rest))
}

fn pointer_segment(path: &str) -> Option<(&str, &str)> {
    let path = path.strip_prefix('/')?;
    path.split_at_checked(memchr::memchr(b'/', path.as_bytes()).unwrap_or(path.len()))
}

/// [`pointer`] for many paths of one document: a path starts at the deepest node it shares with the
/// path before it, so the paths of a nested document do not each walk down from the root.
pub(super) struct Pointers<'t, 'p> {
    root: V<'t>,
    path: &'p str,
    /// The nodes on `path`, each with the end of its own path.
    passed: Vec<(usize, V<'t>)>,
}

impl<'t, 'p> Pointers<'t, 'p> {
    pub(super) const fn new(root: V<'t>) -> Self {
        Self {
            root,
            path: "",
            passed: Vec::new(),
        }
    }

    pub(super) fn get(&mut self, path: &'p str) -> Option<V<'t>> {
        let shared = shared_len(self.path.as_bytes(), path.as_bytes());
        while self.passed.last().is_some_and(|&(end, _)| {
            end > shared || !matches!(path.as_bytes().get(end), None | Some(b'/'))
        }) {
            self.passed.pop();
        }
        self.path = path;
        let (end, mut at) = self.passed.last().copied().unwrap_or((0, self.root));
        let mut rest = path.get(end..)?;
        while !rest.is_empty() {
            (at, rest) = pointer_step(at, rest)?;
            // A typed children list is read together with its index, never on its own.
            if at.as_array().is_none() {
                self.passed.push((path.len() - rest.len(), at));
            }
        }
        Some(at)
    }
}

/// The length of the common start of `a` and `b`.
fn shared_len(a: &[u8], b: &[u8]) -> usize {
    const STEP: usize = 32;
    let whole = a
        .chunks_exact(STEP)
        .zip(b.chunks_exact(STEP))
        .take_while(|(a, b)| a == b)
        .count()
        * STEP;
    let tail = |bytes| <[u8]>::iter(bytes).skip(whole);
    whole + tail(a).zip(tail(b)).take_while(|(a, b)| a == b).count()
}

fn pointer_index(raw: &str) -> Option<usize> {
    if raw.starts_with('+') || (raw.starts_with('0') && raw.len() != 1) {
        return None;
    }
    raw.parse().ok()
}

pub fn is_inline_parent<'t>(n: impl Into<V<'t>>) -> bool {
    // No wildcard: a node type added to the schema fails this match until it is classified.
    match kind(n) {
        NodeKind::Paragraph
        | NodeKind::Heading
        | NodeKind::DefinitionTerm
        | NodeKind::CellParagraph
        | NodeKind::Line
        | NodeKind::CitationDefinition
        | NodeKind::SnippetDefinition
        | NodeKind::Emphasis
        | NodeKind::Strong
        | NodeKind::Underline
        | NodeKind::Strike
        | NodeKind::Highlight
        | NodeKind::Superscript
        | NodeKind::Subscript
        | NodeKind::Insert
        | NodeKind::Delete
        | NodeKind::Span
        | NodeKind::Link
        | NodeKind::InlineFootnote
        | NodeKind::InlineExtension
        | NodeKind::LeafExtension
        | NodeKind::SmallCaps => true,
        NodeKind::Abbreviation
        | NodeKind::AbbreviationDef
        | NodeKind::Admonition
        | NodeKind::Autolink
        | NodeKind::BlockExtension
        | NodeKind::BlockQuote
        | NodeKind::Caption
        | NodeKind::CaptionNumber
        | NodeKind::Citation
        | NodeKind::CitationGroup
        | NodeKind::Code
        | NodeKind::CodeBlock
        | NodeKind::Comment
        | NodeKind::CriticComment
        | NodeKind::DefinitionDescription
        | NodeKind::DefinitionList
        | NodeKind::Directive
        | NodeKind::Div
        | NodeKind::Document
        | NodeKind::FigureGroup
        | NodeKind::Footnote
        | NodeKind::FootnoteRef
        | NodeKind::Frontmatter
        | NodeKind::HardBreak
        | NodeKind::Image
        | NodeKind::Include
        | NodeKind::LineBlock
        | NodeKind::LinkReferenceDefinition
        | NodeKind::List
        | NodeKind::ListItem
        | NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::Mention
        | NodeKind::NonBreakingSpace
        | NodeKind::RawBlock
        | NodeKind::RawInline
        | NodeKind::Ruby
        | NodeKind::RubyPair
        | NodeKind::Section
        | NodeKind::SmartPunctuation
        | NodeKind::SnippetUse
        | NodeKind::SoftBreak
        | NodeKind::Symbol
        | NodeKind::Table
        | NodeKind::TableBody
        | NodeKind::TableCell
        | NodeKind::TableColumn
        | NodeKind::TableFoot
        | NodeKind::TableHead
        | NodeKind::TableRow
        | NodeKind::Tag
        | NodeKind::Text
        | NodeKind::ThematicBreak
        | NodeKind::Xref
        | NodeKind::Unknown => false,
    }
}

/// The slot paths of a node type, and whether one of them is the `title` alone.
struct TypeSlots {
    paths: Vec<Vec<String>>,
    title: bool,
}

/// The table index of a schema node type named in the spec data; `None` for a name the schema lacks.
fn known(name: &str) -> Option<usize> {
    let k = NodeKind::from_name(name);
    (k != NodeKind::Unknown).then_some(k as usize)
}

fn slots_table() -> &'static [Option<TypeSlots>] {
    static SLOTS: OnceLock<Vec<Option<TypeSlots>>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let mut out: Vec<Option<TypeSlots>> = (0..NodeKind::COUNT).map(|_| None).collect();
        for (name, slots) in crate::tables::NODE_SLOTS {
            let Some(at) = known(name) else {
                continue;
            };
            let paths: Vec<Vec<String>> = slots
                .iter()
                .filter(|p| !p.starts_with("metadata."))
                .map(|p| p.split('.').map(str::to_string).collect())
                .collect();
            let title = paths.iter().any(|p| is_step(p, "title"));
            if let Some(slot) = out.get_mut(at) {
                *slot = Some(TypeSlots { paths, title });
            }
        }
        out
    })
}

fn visit_value<'t>(v: V<'t>, step: &str, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    if let Some(items) = v.as_array() {
        f(items, step, false);
    } else if v.is_object()
        && v.get("type").is_some()
        && let Some(one) = Arr::one(v)
    {
        f(one, step, true);
    }
}

fn visit_path<'t>(v: V<'t>, parts: &[String], step: &str, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    let Some((first, rest)) = parts.split_first() else {
        visit_value(v, step, f);
        return;
    };
    if first == "*" {
        if let Some(items) = v.as_array() {
            for (k, inner) in items.iter().enumerate() {
                visit_path(inner, rest, &join_step(step, &k.to_string()), f);
            }
        } else if v.is_object() {
            v.each(&mut |k, inner| visit_path(inner, rest, &join_step(step, k), f));
        }
        return;
    }
    if let Some(inner) = v.get(first.as_str()) {
        visit_path(inner, rest, &join_step(step, first), f);
    }
}

fn join_step<'a>(step: &str, name: &'a str) -> Cow<'a, str> {
    let key = escaped_key(name);
    if step.is_empty() {
        key
    } else {
        Cow::Owned(format!("{step}/{key}"))
    }
}

pub(super) fn escaped_key(name: &str) -> Cow<'_, str> {
    if name.contains(['~', '/']) {
        Cow::Owned(name.replace('~', "~0").replace('/', "~1"))
    } else {
        Cow::Borrowed(name)
    }
}

/// C2-A-024: the slots of a node in their table order; in source order a title
/// precedes the other slots. `f` takes the nodes, the pointer step and whether
/// the slot holds one node.
fn is_step(path: &[String], name: &str) -> bool {
    matches!(path, [only] if only == name)
}

/// The slot paths of a node type, split at their dots, without the metadata slots.
pub fn slot_paths(k: NodeKind) -> &'static [Vec<String>] {
    type_slots(k).map_or(&[], |slots| slots.paths.as_slice())
}

fn type_slots(k: NodeKind) -> Option<&'static TypeSlots> {
    slots_table().get(k as usize)?.as_ref()
}

pub fn for_each_slot<'t>(n: V<'t>, source_order: bool, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    let Some(slots) = type_slots(kind(n)) else {
        return;
    };
    if source_order
        && slots.title
        && let Some(t) = title(n)
    {
        f(t, "title", false);
    }
    for p in &slots.paths {
        if source_order && slots.title && is_step(p, "title") {
            continue;
        }
        if let V::Node(node) = n
            && is_step(p, "children")
        {
            if let Some(kids) = node.children() {
                visit_value(V::Nodes(kids), "children", f);
            }
            continue;
        }
        // The name of a slot holds no character that a pointer step escapes.
        if let [only] = p.as_slice()
            && only != "*"
        {
            if let Some(slot) = n.get(only.as_str()) {
                visit_value(slot, only, f);
            }
            continue;
        }
        visit_path(n, p, "", f);
    }
}

/// Every node below `n` in its slots, depth first.
pub fn descendants<'t>(n: V<'t>, out: &mut Vec<V<'t>>) {
    for_each_slot(n, false, &mut |nodes, _, _| {
        for c in nodes {
            out.push(c);
            descendants(c, out);
        }
    });
}

pub type Fields = Vec<(String, Option<String>)>;

fn results_table() -> &'static [Option<Fields>] {
    static RESULTS: OnceLock<Vec<Option<Fields>>> = OnceLock::new();
    RESULTS.get_or_init(|| {
        let mut out: Vec<Option<Fields>> = (0..NodeKind::COUNT).map(|_| None).collect();
        for (name, fields) in crate::tables::NODE_RESULTS {
            let Some(at) = known(name) else {
                continue;
            };
            let fields = fields
                .iter()
                .map(|(field, when)| ((*field).to_string(), when.map(str::to_string)))
                .collect();
            if let Some(slot) = out.get_mut(at) {
                *slot = Some(fields);
            }
        }
        out
    })
}

/// The result fields of the node's type, `None` for a node without a known type.
pub fn result_fields(node: V<'_>) -> Option<&'static Fields> {
    results(kind(node))
}

/// The result fields of a node type.
pub fn results(k: NodeKind) -> Option<&'static Fields> {
    results_table().get(k as usize)?.as_ref()
}

/// C2-A-162: positions and resolution results are not compared. `fields` is
/// [`result_fields`] of `node`.
pub fn skipped_in(node: V<'_>, fields: Option<&Fields>, name: &str, span_marks: bool) -> bool {
    let Some(fields) = fields else {
        return false;
    };
    if matches!(name, "pos" | "segments" | "srcByteLength") {
        return true;
    }
    let Some((_, when)) = fields.iter().find(|(f, _)| f == name) else {
        return false;
    };
    match when.as_deref() {
        Some("reference use") => has(node, "key"),
        Some("derived from authored span mark") => span_marks,
        _ => true,
    }
}

#[path = "node_equal.rs"]
mod equal;
pub use equal::{
    equal_scalars, list_has_span_marks, lists_equal, trees_equal, unmarked_trees_equal,
};
pub(super) use equal::{is_unset_field, joinable_texts, written_equal, written_lists_equal};

const STANDARD_DATA: [&str; 3] = ["carve.source", "carve.style", "carve.annotation"];
const IDENTITY: &str = "carve.identity";

/// Whether the writer ignores the namespace `name` of a `data` object (C2-A-193).
pub(super) fn is_standard_data(name: &str, identity_v1: bool) -> bool {
    STANDARD_DATA.contains(&name) || (identity_v1 && name == IDENTITY)
}

/// Whether the document `doc` declares version 1 of `carve.identity`.
pub(super) fn declares_identity(doc: V<'_>) -> bool {
    let entries = doc.get("extensions").and_then(V::as_array);
    entries.is_some_and(|items| {
        items
            .iter()
            .any(|entry| s(entry, "name") == Some(IDENTITY) && s(entry, "version") == Some("1"))
    })
}

/// Whether [`without_standard_data`] changes `n`: an object below it holds a `data` object that is empty or
/// holds a standard namespace.
pub fn holds_standard_data(n: V<'_>, identity_v1: bool) -> bool {
    if let Some(items) = n.as_array() {
        return items
            .iter()
            .any(|item| holds_standard_data(item, identity_v1));
    }
    if !n.is_object() {
        return false;
    }
    if n.get("id").is_some() {
        return true;
    }
    if let Some(d) = n.get("data").filter(|d| d.is_object()) {
        let mut empty = true;
        d.each(&mut |_, _| empty = false);
        if empty
            || STANDARD_DATA.iter().any(|k| d.get(k).is_some())
            || (identity_v1 && d.get(IDENTITY).is_some())
        {
            return true;
        }
    }
    let mut found = false;
    n.each(&mut |_, value| found = found || holds_standard_data(value, identity_v1));
    found
}

/// `n` without the standard data namespaces (C2-A-193).
/// C2-I-036, C2-W-117: whether a node that hosts no attribute block carries attributes the writer leaves out.
pub fn holds_atom_attributes(n: V<'_>) -> bool {
    let mut pending = vec![n];
    while let Some(v) = pending.pop() {
        if let Some(items) = v.as_array() {
            pending.extend(items.iter());
            continue;
        }
        if !v.is_object() {
            continue;
        }
        if super::inline::NO_HOSTS.contains(&kind(v))
            && ["attrs", "lang", "dir"].iter().any(|f| v.get(f).is_some())
        {
            return true;
        }
        v.each(&mut |_, child| pending.push(child));
    }
    false
}

/// `n` without the attributes of the atoms that host none (C2-I-036).
pub fn without_atom_attributes(n: V<'_>) -> Value {
    let mut copy = n.to_value();
    strip_atom_attributes(&mut copy);
    copy
}

fn strip_atom_attributes(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if m.get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| super::inline::NO_HOSTS.contains(&NodeKind::from_name(t)))
            {
                for field in ["attrs", "lang", "dir"] {
                    m.remove(field);
                }
            }
            m.values_mut().for_each(strip_atom_attributes);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_atom_attributes),
        _ => {}
    }
}

pub fn without_standard_data(n: V<'_>, identity_v1: bool) -> Value {
    let mut copy = n.to_value();
    strip_data(&mut copy, identity_v1);
    copy
}

fn strip_data(v: &mut Value, identity_v1: bool) {
    match v {
        Value::Object(m) => {
            if m.get("type").is_some() {
                m.remove("id");
            }
            if let Some(Value::Object(d)) = m.get_mut("data") {
                d.retain(|k, _| !is_standard_data(k, identity_v1));
                if d.is_empty() {
                    m.remove("data");
                }
            }
            m.values_mut()
                .for_each(|value| strip_data(value, identity_v1));
        }
        Value::Array(a) => a
            .iter_mut()
            .for_each(|value| strip_data(value, identity_v1)),
        _ => {}
    }
}

/// The line endings an inline node spells: its breaks and the newlines of the values below it, as [`plain_text`]
/// writes them.
pub fn newlines(n: V<'_>) -> usize {
    match kind(n) {
        NodeKind::Text
        | NodeKind::Code
        | NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::RawInline
        | NodeKind::SmartPunctuation => s(n, "value")
            .or_else(|| s(n, "text"))
            .map_or(0, |v| v.bytes().filter(|&b| b == b'\n').count()),
        NodeKind::SoftBreak | NodeKind::HardBreak => 1,
        _ => children(n).iter().map(newlines).sum(),
    }
}

/// The line endings a parsed inline node spans in its source: also those its children do not hold, such as the
/// line ending inside a reference key (`[a][b` / `c]`).
pub fn source_newlines(n: V<'_>) -> usize {
    let spanned = pos_field(n, "endLine")
        .zip(pos_field(n, "startLine"))
        .and_then(|(end, start)| usize::try_from(end - start).ok());
    newlines(n).max(spanned.unwrap_or(0))
}

/// The plain text of inline nodes (C2-B-120).
pub fn plain_text(nodes: Arr<'_>) -> String {
    let mut out = String::new();
    plain_parts(nodes, &mut |_, part| out.push_str(part));
    out
}

/// Visit the exact pieces used by C2-B-120 in their flattened order.
pub(super) fn plain_parts<'t>(nodes: Arr<'t>, visit: &mut impl FnMut(V<'t>, &'t str)) {
    for n in nodes {
        match kind(n) {
            NodeKind::Text
            | NodeKind::Code
            | NodeKind::LiteralInline
            | NodeKind::Math
            | NodeKind::RawInline
            | NodeKind::SmartPunctuation => {
                visit(n, s(n, "value").or_else(|| s(n, "text")).unwrap_or(""));
            }
            NodeKind::SoftBreak | NodeKind::HardBreak => visit(n, "\n"),
            NodeKind::NonBreakingSpace => visit(n, "\u{a0}"),
            _ => plain_parts(children(n), visit),
        }
    }
}

/// The JSON pointer of each wanted node in the document, by identity, and its rank in the document
/// order of C2-L-011: a node before the nodes inside it, the slots in source order.
pub fn places(doc: V<'_>, wanted: &AddrSet<usize>) -> AddrMap<usize, (String, usize)> {
    let mut found = AddrMap::default();
    if wanted.is_empty() {
        return found;
    }
    let mut stack: Vec<(V<'_>, String)> = vec![(doc, String::new())];
    let mut rank = 0;
    let mut inner = Vec::new();
    while let Some((n, path)) = stack.pop() {
        if wanted.contains(&id(n)) {
            found.insert(id(n), (path.clone(), rank));
            if found.len() == wanted.len() {
                break;
            }
        }
        rank += 1;
        for_each_slot(n, true, &mut |nodes, step, single| {
            if single {
                if let Some(c) = nodes.first() {
                    inner.push((c, format!("{path}/{step}")));
                }
            } else {
                for (i, c) in nodes.iter().enumerate() {
                    inner.push((c, format!("{path}/{step}/{i}")));
                }
            }
        });
        stack.extend(inner.drain(..).rev());
    }
    found
}

/// One step down from `node` along `segments`: the node a slot holds there and how many segments name it.
pub fn descend<'t>(node: V<'t>, segments: &[&str]) -> Option<(V<'t>, usize)> {
    let fast = match node {
        V::Json(value) => descend_json(value, segments),
        V::Imp(value) => descend_json(value, segments),
        _ => None,
    };
    if let Some(found) = fast {
        return found;
    }
    let mut next = None;
    for_each_slot(node, true, &mut |nodes, step, single| {
        if next.is_some() {
            return;
        }
        let used = step.split('/').count();
        if segments
            .get(..used)
            .is_none_or(|s| !step.split('/').eq(s.iter().copied()))
        {
            return;
        }
        let index = if single {
            Some(0)
        } else {
            index_at(segments, used)
        };
        if let Some(c) = index.and_then(|i| nodes.get(i)) {
            next = Some((c, used + usize::from(!single)));
        }
    });
    next
}

fn index_at(segments: &[&str], at: usize) -> Option<usize> {
    segments
        .get(at)
        .filter(|t| **t == "0" || !t.starts_with('0'))
        .and_then(|t| t.parse::<usize>().ok())
}

/// [`descend`] in a JSON value without a walk of every slot; `None` where a slot path has a wildcard.
fn descend_json<'t, J: JsonTree>(node: &'t J, segments: &[&str]) -> Option<Option<(V<'t>, usize)>> {
    for p in slot_paths(kind(node.view())) {
        if p.iter().any(|part| part == "*") {
            return None;
        }
        if !segments
            .get(..p.len())
            .is_some_and(|names| p.iter().zip(names).all(|(part, name)| part == name))
        {
            continue;
        }
        let Some(value) = p.iter().try_fold(node, |v, part| v.field(part)) else {
            continue;
        };
        let next = if let Some(items) = value.items() {
            index_at(segments, p.len())
                .and_then(|i| items.get(i))
                .map(|c| (c.view(), p.len() + 1))
        } else if value.entries().is_some() && value.field("type").is_some() {
            Some((value.view(), p.len()))
        } else {
            None
        };
        if next.is_some() {
            return Some(next);
        }
    }
    Some(None)
}

pub(super) fn dash_width(node: V<'_>) -> Option<usize> {
    if kind(node) != NodeKind::SmartPunctuation || has(node, "attrs") {
        return None;
    }
    let source = s(node, "source")?;
    crate::tables::SMART_DASHES
        .iter()
        .find(|(_, spelling, _)| *spelling == source)
        .map(|(_, spelling, _)| spelling.len())
}

#[cfg(test)]
mod tests {
    use super::trees_equal;
    use serde_json::{Value, json};

    fn paragraph(children: &[Value]) -> Value {
        json!({ "type": "paragraph", "children": children })
    }

    #[test]
    fn adjacent_texts_join_only_where_their_other_fields_agree() {
        let with = |v: &str, lang: &str| json!({ "type": "text", "value": v, "lang": lang });
        let text = |v: &str| json!({ "type": "text", "value": v });
        let one = paragraph(&[with("ab", "de")]);
        assert!(trees_equal(
            &paragraph(&[with("a", "de"), with("b", "de")]),
            &one
        ));
        assert!(!trees_equal(
            &paragraph(&[with("a", "de"), with("b", "fr")]),
            &one
        ));
        assert!(!trees_equal(
            &paragraph(&[with("a", "de"), text("b")]),
            &one
        ));
        let null = json!({ "type": "text", "value": "b", "lang": null });
        assert!(!trees_equal(
            &paragraph(&[text("a"), null]),
            &paragraph(&[text("ab")])
        ));
        assert!(trees_equal(
            &paragraph(&[text("a"), text("b")]),
            &paragraph(&[text("ab")])
        ));
    }
}
