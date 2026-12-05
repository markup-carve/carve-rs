//! The escaping test of the writer (C2-W-088 to C2-W-091): the written blocks
//! are parsed again and compared with the tree they were written from. Where
//! the parse reads a construct that the tree does not hold, the opener of that
//! construct takes a backslash; where a construct of the tree did not form, it
//! takes its other spelling (C2-W-005). What neither repairs is a loss.

use super::inline::{
    AT_PAIRED_END, IN_BRACKET, IN_CELL, IN_EMPHASIS, IN_NOTE, IN_STRONG, escape_offsets,
    first_from, key_is_content, spelled_end, write_inlines,
};
use super::kinds::KindBlocks;
use super::node::{
    Fields, N, caption, children, has, id, is_break, is_inline_parent, outer_text, result_fields,
    s, skipped_in, span, text, title, ty, written_inlines,
};
use super::state::{Attempt, PLACE_COLUMNS, ProbeResult, Spelling, Writer};
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

fn refs(nodes: Arr<'_>) -> Vec<V<'_>> {
    nodes.iter().collect()
}

/// Written text for the read-back check and the arena its parse lives in: the
/// tree is read through a view and dropped with the arena, never built as JSON.
pub struct Chunk {
    text: String,
    arena: crate::Arena,
    /// C2-I-118: the constructs open around the written content where it stands.
    open_above: usize,
}

impl Chunk {
    pub fn new(text: String) -> Self {
        Self::nested(text, 0)
    }

    /// Content written apart from the `open_above` constructs around it, read as nesting no deeper than in place.
    pub fn nested(text: String, open_above: usize) -> Self {
        let arena = crate::Arena::for_input(&text);
        Self {
            text,
            arena,
            open_above,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// The tree with the definitions of the document `w` writes.
    pub fn parse<'c>(&'c self, w: &mut Writer<'_>) -> V<'c> {
        let keys = std::sync::Arc::clone(&w.link_keys);
        self.parse_keys(w, Some(&keys))
    }

    /// The pre-resolve tree with the link keys `keys` and the abbreviations of
    /// the document in scope. Each call counts toward the repair limit.
    pub fn parse_keys<'c>(&'c self, w: &mut Writer<'_>, keys: Option<&HashSet<String>>) -> V<'c> {
        w.parses += 1;
        w.work_chars = w.work_chars.saturating_add(self.text.len());
        self.read(w, keys)
    }

    /// The tree as [`Self::parse_keys`] reads it, counted toward no limit.
    pub fn read<'c>(&'c self, w: &Writer<'_>, keys: Option<&HashSet<String>>) -> V<'c> {
        #[cfg(test)]
        super::READ_CHARS.with(|count| count.set(count.get() + self.text.len()));
        let source = crate::source::Source::new(&self.text);
        let out = crate::block::scan(&source);
        let (doc, _) = crate::tree::build_nested(
            &source,
            &self.arena,
            out.events,
            (keys, &w.abbreviations),
            self.open_above,
        );
        if w.extensions.is_empty() {
            return V::Doc(self.arena.alloc(doc));
        }
        let mut v = serde_json::to_value(&doc).unwrap_or_default();
        if let Some(m) = v.as_object_mut() {
            m.insert("type".into(), "document".into());
        }
        super::extension::apply_claims(&mut v, &w.extensions, &self.text, &w.scope());
        V::Json(self.arena.json(v))
    }

    /// The tree of the whole written document, for the check of C2-W-144; it is
    /// no repair parse of a group, so it counts toward no limit.
    pub fn read_written<'c>(&'c self, w: &Writer<'_>) -> V<'c> {
        self.read(w, Some(&w.link_keys))
    }
}

/// C2-W-133: whether the repairs of the document have parsed more than its budget.
pub fn exhausted(w: &Writer<'_>) -> bool {
    w.work_chars > w.work_limit || w.work_chars > w.work_cap
}

/// What a construct of the parse was, as far as the chains of one round read it.
#[derive(Debug, Clone)]
pub struct Built {
    kind: String,
    start: Option<usize>,
    holds_closer: bool,
}

/// One comparison of written blocks with their parse: what it asks the next write to change.
#[derive(Default)]
pub struct Check<'t> {
    pub escapes: Vec<(N<'t>, usize)>,
    /// The entries of `escapes` by node, kept with it by `add_escape` and `drop_escape`.
    pub(super) escaped: AddrMap<usize, usize>,
    pub retracted: Vec<(N<'t>, usize)>,
    /// Repairs behind a node that its own earlier repair may close in place.
    pub behind: HashSet<(usize, usize)>,
    /// A trailing text repair before a tree node; a construct in that text can replace it.
    pub before_node: Vec<(N<'t>, usize)>,
    /// C2-W-125: escapes an earlier case placed in the text a brace of case one now repairs; they come
    /// out when the text reads back without them.
    pub ousted: Vec<(N<'t>, usize)>,
    pub trials: Vec<(N<'t>, usize)>,
    pub marks: AddrMap<usize, AddrMap<usize, bool>>,
    pub forms: Vec<N<'t>>,
    pub respelled: AddrSet<usize>,
    pub misaligned: bool,
    pub losses: Vec<(N<'t>, Option<String>)>,
    /// For a text in `losses`: the offset in its value of the first character that does not read back.
    pub value_at: AddrMap<usize, usize>,
    pub flags: u32,
    pub span_marks: bool,
    pub identity_v1: Option<()>,
    pub owner: Option<N<'t>>,
    pub chains: Vec<(N<'t>, usize, Built)>,
    pub source: Option<String>,
    /// C2-W-088: the escapes that make a line opener text, by node and offset.
    pub line_escapes: HashSet<(usize, usize)>,
    /// Escapes of a closer that ended a node early (C2-W-125 case five): a
    /// probe round gives them no kind (C2-W-088, CC-1568).
    pub closers: HashSet<(usize, usize)>,
    /// C2-W-088: the escapes of block openers behind the marker of another block on the same line, which give no kind.
    pub own_escapes: HashSet<(usize, usize)>,
    /// The text whose start the parse read as a task box (`escape_task_box`).
    pub boxed: Option<usize>,
    /// C2-W-125: a closer inside the content under comparison took a backslash because it ended the content early.
    pub cut: bool,
    /// C2-I-118: the `[` openers this round escaped where the parse read a construct over text, each with its
    /// text and the end of the construct there.
    pub capped: Vec<(N<'t>, usize, usize)>,
    /// C2-W-125 case eight: the text `^[` kept bare in this round while their early closers took the backslash.
    pub early_closers: usize,
    /// C2-W-125 case eight: the text `^[` whose early closer this round already escaped, by node and offset.
    pub notes_done: HashSet<(usize, usize)>,
    /// C2-W-088: the escapes of the openers of constructs the parse holds and the tree does not.
    pub constructs: Vec<(N<'t>, usize)>,
    /// The tree node where a list comparison first stopped at a difference it could not resync: the constructs
    /// behind it are reported (C2-W-088).
    pub stop_node: Option<N<'t>>,
    /// The openers `report_unheld` reported, by node and offset.
    pub unheld: Vec<(N<'t>, usize)>,
    /// Text already scanned for note openers in this comparison: backing slice, end, and retraction count.
    pub(super) note_scan: Option<(usize, usize, usize)>,
}

impl<'t> Check<'t> {
    pub fn changes(&self) -> usize {
        self.escapes.len() + self.forms.len() + self.retracted.len()
    }

    fn add_escape(&mut self, node: N<'t>, at: usize) {
        self.escapes.push((node, at));
        *self.escaped.entry(id(node)).or_default() += 1;
    }

    /// Takes the first escape of `escapes` at byte `at` of the node `node` out; false where there is none.
    pub fn drop_escape(&mut self, node: usize, at: usize) -> bool {
        let Some(p) = self
            .escapes
            .iter()
            .position(|&(n, a)| id(n) == node && a == at)
        else {
            return false;
        };
        self.escapes.remove(p);
        // A later note check must revisit a prefix whose opener became bare again.
        self.note_scan = None;
        if let Some(count) = self.escaped.get_mut(&node) {
            *count -= 1;
            if *count == 0 {
                self.escaped.remove(&node);
            }
        }
        true
    }

    /// Takes every escape of `escapes` at byte `at` of the node `node` out.
    pub fn drop_escapes(&mut self, node: usize, at: usize) {
        while self.drop_escape(node, at) {}
    }

    /// Whether `escapes` holds an escape in the node `node`.
    fn escapes_in(&self, node: usize) -> bool {
        self.escaped.contains_key(&node)
    }
}

fn same_value(a: V<'_>, b: Option<V<'_>>) -> bool {
    let Some(b) = b else { return false };
    match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => {
            return x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, Some(q)));
        }
        (None, None) => {}
        _ => return false,
    }
    match (a.is_object(), b.is_object()) {
        (true, true) => same_fields(a, b),
        (false, false) => super::node::equal_scalars(a, b),
        _ => false,
    }
}

fn same_fields(l: V<'_>, r: V<'_>) -> bool {
    let (lf, rf) = (result_fields(l), result_fields(r));
    let mut same = true;
    l.each(&mut |k, v| {
        same = same && (skipped_in(l, lf, k, false) || same_value(v, r.get(k)));
    });
    r.each(&mut |k, _| {
        same = same && (skipped_in(r, rf, k, false) || l.get(k).is_some());
    });
    same
}

fn is_compared(c: &Check<'_>, node: V<'_>, fields: Option<&Fields>, name: &str) -> bool {
    if matches!(name, "children" | "caption") {
        return false;
    }
    if name == "data"
        && node.get("data").filter(|d| d.is_object()).is_some_and(|d| {
            let mut standard = true;
            d.each(&mut |k, _| {
                standard = standard
                    && (matches!(k, "carve.source" | "carve.style" | "carve.annotation")
                        || (c.identity_v1.is_some() && k == "carve.identity"));
            });
            standard
        })
    {
        return false;
    }
    if name == "title" {
        return title(node).is_none();
    }
    !node.is_object() || !skipped_in(node, fields, name, c.span_marks)
}

/// C2-W-136: the `attrs` of `e` without the keys the writer reported and did not write.
fn written_attrs(w: &Writer<'_>, e: V<'_>) -> Option<Value> {
    let a = e.get("attrs")?;
    let Some(keys) = w.sp.lost_keys.get(&id(e)) else {
        return Some(a.to_value());
    };
    let mut rest = a.to_value().as_object()?.clone();
    let kept: Vec<Value> = super::node::key_values(e)
        .into_iter()
        .filter(|(k, _)| !keys.iter().any(|x| x == k))
        .map(|(k, v)| serde_json::json!([k, v]))
        .collect();
    let empty = kept.is_empty();
    if empty {
        rest.remove("keyValues");
    } else {
        rest.insert("keyValues".into(), Value::Array(kept));
    }
    let no_classes = super::node::classes(e).is_empty();
    if rest.get("id").is_none() && no_classes && empty {
        return None;
    }
    Some(Value::Object(rest))
}

/// Whether the field `name` of `e` reads back as `other`, the same field of the parse.
fn field_differs(w: &Writer<'_>, e: V<'_>, name: &str, field: V<'_>, other: Option<V<'_>>) -> bool {
    if name == "attrs" && w.sp.lost_keys.contains_key(&id(e)) {
        return written_attrs(w, e).is_some_and(|v| !same_value(V::Json(&v), other));
    }
    !same_value(field, other)
}

/// [`differing_field`] of two typed nodes, their fields zipped; `None` for two node types.
fn differing_node_field(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: V<'_>,
    a: V<'_>,
) -> Option<Option<&'static str>> {
    let (V::Node(x), V::Node(y)) = (e, a) else {
        return None;
    };
    // Two nodes of one type share their result fields.
    let fields = result_fields(e);
    let (mut first, mut extra) = (None, None);
    let zipped = x.view_zip(y, &mut |name, field, other| match field {
        Some(field) => {
            if first.is_none()
                && is_compared(c, e, fields, name)
                && field_differs(w, e, name, field, other)
            {
                first = Some(name);
            }
        }
        None => {
            if extra.is_none() && is_compared(c, a, fields, name) {
                extra = Some(name);
            }
        }
    });
    zipped.then(|| first.or(extra))
}

/// The name of the first field in which `e` and `a` differ.
fn differing_field(w: &Writer<'_>, c: &Check<'_>, e: V<'_>, a: V<'_>) -> Option<String> {
    if !(e.is_object() && a.is_object()) {
        return None;
    }
    // C2-W-011: empty brackets spell a decorative image without a loss.
    if ty(e) == "image" && has(e, "decorative") && super::node::trees_equal(e, a) {
        return None;
    }
    if ty(e) == "smart_punctuation" && ty(a) == "smart_punctuation" && s(e, "kind") != s(a, "kind")
    {
        return Some("kind".to_string());
    }
    if let Some(name) = differing_node_field(w, c, e, a) {
        return name.map(str::to_string);
    }
    differing_field_generic(w, c, e, a)
}

fn differing_field_generic(w: &Writer<'_>, c: &Check<'_>, e: V<'_>, a: V<'_>) -> Option<String> {
    let (ef, af) = (result_fields(e), result_fields(a));
    let mut first = None;
    e.each(&mut |name, field| {
        if first.is_some() || !is_compared(c, e, ef, name) {
            return;
        }
        if field_differs(w, e, name, field, a.get(name)) {
            first = Some(name);
        }
    });
    if let Some(name) = first {
        return Some(name.to_string());
    }
    let mut extra = None;
    a.each(&mut |name, _| {
        if extra.is_none() && e.get(name).is_none() && is_compared(c, a, af, name) {
            extra = Some(name.to_string());
        }
    });
    extra
}

fn change_form<'t>(c: &mut Check<'t>, node: N<'t>) {
    c.forms.push(node);
    c.respelled.insert(id(node));
}

fn mark(c: &mut Check<'_>, node: V<'_>, at: usize, escaped: bool) {
    c.marks.entry(id(node)).or_default().insert(at, escaped);
}

fn is_escaped(w: &Writer<'_>, c: &Check<'_>, node: V<'_>, at: usize) -> bool {
    if let Some(&asked) = c.marks.get(&id(node)).and_then(|m| m.get(&at)) {
        return asked;
    }
    let written = w.escapes_of(node);
    written.get(first_from(written, at)) == Some(&at)
}

/// Asks for a backslash before the byte `at` of the text node. False where that character takes none.
pub fn escape_at<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>, at: usize) -> bool {
    let b = text(node).as_bytes();
    if !b.get(at).is_some_and(u8::is_ascii_punctuation) || is_escaped(w, c, node, at) {
        return false;
    }
    // C2-A-175: text written for a lost node takes only the escapes of the bracket it stands in.
    if w.lost_content.contains(&id(node)) && !matches!(b.get(at), Some(b'[' | b']')) {
        return false;
    }
    c.add_escape(node, at);
    mark(c, node, at, true);
    true
}

fn escape_at_opt<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>, at: Option<usize>) -> bool {
    at.is_some_and(|at| escape_at(w, c, node, at))
}

/// The offsets at which a line that reads as a block opener can be made text, best first (C2-W-092).
/// Behind the blanks that start the line, which the parse drops (C2-B-027).
fn opener_offsets(value: &str) -> Vec<usize> {
    let lead = value
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let value = value.get(lead..).unwrap_or("");
    let mut offsets = Vec::new();
    if value.starts_with("--") {
        offsets.push(lead + 1);
    }
    offsets.push(lead);
    let b = value.as_bytes();
    let end = b.iter().take_while(|c| c.is_ascii_alphanumeric()).count();
    if end > 0
        && b.get(end).is_some_and(|c| {
            crate::tables::WRITER_ORDERED_DELIMITERS
                .as_bytes()
                .contains(c)
        })
    {
        offsets.push(lead + end);
    }
    offsets
}

/// The line that starts at `nodes[from]` opened a block: escapes its opener (C2-W-090, C2-W-092).
fn escape_line_start<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) {
    c.misaligned = true;
    if escape_attribute_lines_above(w, c, nodes, from, owner) {
        return;
    }
    let first = nodes.get(from).copied();
    let before = c.escapes.len();
    if let Some(mark) = escape_run_opener_at(w, c, nodes, from) {
        for (n, at) in c.escapes.get(before..).unwrap_or(&[]) {
            c.line_escapes.insert((id(*n), *at));
        }
        escape_nested_openers(w, c, nodes, from, mark);
        return;
    }
    let mut at = from + 1;
    while let Some(&n) = nodes.get(at) {
        if is_break(Some(n)) {
            break;
        }
        if ty(n) == "text" && escape_at(w, c, n, 0) {
            return;
        }
        at += 1;
    }
    match first {
        Some(f) if has_other_form(w, c, f) => change_form(c, f),
        _ => c.losses.push((first.unwrap_or(owner), None)),
    }
}

/// C2-I-028: the first lines of a block that are each a whole attribute block read as attribute lines, so the line
/// at `nodes[from]` behind them starts a block of its own; the first brace takes the backslash (C2-W-125 case one).
fn escape_attribute_lines_above<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) -> bool {
    let Some(&first) = nodes.first() else {
        return false;
    };
    if from == 0
        || !is_break(nodes.get(from - 1).copied())
        || children(owner).first().map(id) != Some(id(first))
    {
        return false;
    }
    let mut line = String::new();
    for &n in nodes.get(..from).unwrap_or(&[]) {
        if is_break(Some(n)) {
            let t = line.trim_end_matches([' ', '\t']);
            if crate::attr::parse_block(t, 0).is_none_or(|(_, end)| end != t.len()) {
                return false;
            }
            line.clear();
        } else if ty(n) == "text" {
            line.push_str(text(n));
        } else {
            return false;
        }
    }
    // C2-W-088: the bare parse held these braces as paragraph text, so the backslash reports no kind.
    let placed = escape_at(w, c, first, 0);
    if placed {
        c.own_escapes.insert((id(first), 0));
    }
    placed
}

fn has_other_form(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> bool {
    if w.form(node) > 0 || c.respelled.contains(&id(node)) {
        return false;
    }
    // C2-W-069: a pair braced for its content or place has no bare form; asking for one would only restart the rounds.
    if matches!(ty(node), "emphasis" | "strong") {
        return !w.braced_anyway.contains(&id(node));
    }
    if ty(node) == "comment" {
        return true;
    }
    has(node, "key") && w.recorded_raw(node).is_some()
}

/// The last text node below `node`, or `node` itself where it is one.
pub(super) fn last_text(node: Option<V<'_>>) -> Option<V<'_>> {
    let mut at = node?;
    loop {
        if ty(at) == "text" {
            return Some(at);
        }
        at = children(at).last()?;
    }
}

fn ends_line_with_cr(value: &str, at: usize) -> bool {
    value.as_bytes().get(past_blanks(value, at)) == Some(&b'\r')
}

fn past_blanks(value: &str, at: usize) -> usize {
    let b = value.as_bytes();
    let mut k = at;
    while matches!(b.get(k), Some(b' ' | b'\t')) {
        k += 1;
    }
    k
}

/// C2-W-117: the value of text `e` does not read back from offset `at` on. A run of texts the writer joined
/// is reported at the text that holds that offset.
fn lose_value<'t>(c: &mut Check<'t>, e: N<'t>, at: usize) {
    c.value_at.entry(id(e)).or_insert(at);
    c.losses.push((e, Some("value".into())));
}

const JOINING: &[u8] = b"\\!^$`";

pub(super) fn closing_mark(t: &str) -> Option<u8> {
    Some(match t {
        "emphasis" => b'/',
        "strong" => b'*',
        "underline" => b'_',
        "strike" => b'~',
        "highlight" => b'=',
        "superscript" => b'^',
        "subscript" => b',',
        "insert" => b'+',
        "delete" => b'-',
        "span" | "link" | "inline_footnote" | "inline_extension" => b']',
        _ => return None,
    })
}

fn escape_end<'t>(w: &Writer<'t>, c: &mut Check<'t>, t: Option<N<'t>>, braces: bool) -> bool {
    escape_end_before(w, c, t, braces, false)
}

/// `escape_end` for the last text of a node whose closer follows it. No closer starts with a bracket or a
/// backtick, so there only a backslash or a backtick reads on into it: `!`, `^` and `$` stay text.
fn escape_end_before<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    t: Option<N<'t>>,
    braces: bool,
    closer: bool,
) -> bool {
    let Some(t) = t else { return false };
    let value = text(t);
    if let Some(&last) = value.as_bytes().last() {
        let joins = !closer || matches!(last, b'\\' | b'`');
        if JOINING.contains(&last) && joins && escape_at(w, c, t, value.len() - 1) {
            return true;
        }
    }
    braces && escape_at_opt(w, c, t, value.rfind('{'))
}

fn escape_in_content<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = closing_mark(ty(e)) else {
        return false;
    };
    if !has(e, "children") {
        return false;
    }
    let kids = refs(children(e));
    escape_closer(w, c, &kids, 0, 0, m) || (m == b']' && escape_mark(w, c, &kids, 0, 0, b'['))
}

fn joins_next(es: &[N<'_>], i: usize) -> bool {
    let value = i
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)))
        .map_or("", text);
    value.as_bytes().last().is_some_and(|b| JOINING.contains(b))
}

fn escape_owner_mark<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = c.owner.and_then(|o| closing_mark(ty(o))) else {
        return false;
    };
    if !has(e, "children") {
        return false;
    }
    let kids = refs(children(e));
    escape_closer(w, c, &kids, 0, 0, m) || (m == b']' && escape_mark(w, c, &kids, 0, 0, b'['))
}

fn escape_before<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let before = i
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)));
    let Some(&e) = es.get(i) else { return false };
    if escape_end(w, c, before, true) {
        if let Some((node, at)) = c.escapes.last() {
            c.before_node.push((*node, *at));
        }
        return true;
    }
    escape_name_sigil(w, c, before, e) || escape_before_extension(w, c, es, i)
}

/// C2-I-129: preserve an extension after a literal colon, including across braced comments.
fn escape_before_extension<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if ty(e) != "inline_extension" || !write_inlines(w, &[e], c.flags).starts_with(':') {
        return false;
    }
    let mut at = i;
    while at
        .checked_sub(1)
        .and_then(|i| es.get(i))
        .is_some_and(|node| ty(node) == "comment" && s(node, "form") == Some("braced"))
    {
        at -= 1;
    }
    let Some(t) = at
        .checked_sub(1)
        .and_then(|p| es.get(p))
        .and_then(|n| last_text(Some(*n)))
    else {
        return false;
    };
    text(t).ends_with(':') && escape_at(w, c, t, text(t).len() - 1)
}

fn is_extension_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn escape_name_sigil<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    t: Option<N<'t>>,
    e: N<'t>,
) -> bool {
    let Some(t) = t else { return false };
    let flags = c.flags;
    if !write_inlines(w, &[e], flags).starts_with('[') {
        return false;
    }
    let b = text(t).as_bytes();
    if matches!(b.last(), Some(b'-' | b'_')) {
        return false;
    }
    let mut start = b.len();
    while start > 0 && b.get(start - 1).is_some_and(|&x| is_extension_name_char(x)) {
        start -= 1;
    }
    while start < b.len()
        && b.get(start)
            .is_some_and(|&x| x == b'-' || x.is_ascii_digit())
    {
        start += 1;
    }
    start < b.len()
        && start > 0
        && b.get(start - 1) == Some(&b':')
        && (start < 2 || b.get(start - 2) != Some(&b':'))
        && escape_at(w, c, t, start - 1)
}

fn escape_content_start<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let Some(m) = closing_mark(ty(e)) else {
        return false;
    };
    let Some(first) = children(e).first() else {
        return false;
    };
    m != b']'
        && ty(first) == "text"
        && text(first).as_bytes().first() == Some(&m)
        && escape_at(w, c, first, 0)
}

fn escape_footnote_brace<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if ty(e) != "inline_footnote" {
        return false;
    }
    let kids = children(e);
    let (Some(first), Some(last)) = (kids.first(), kids.last()) else {
        return false;
    };
    if ty(first) != "text" || ty(last) != "comment" || s(last, "form") != Some("line") {
        return false;
    }
    if !kids.iter().any(|n| matches!(ty(n), "strong" | "emphasis")) {
        return false;
    }
    let b = text(first).as_bytes();
    let brace = b
        .windows(2)
        .position(|p| p.first() == Some(&b'{') && matches!(p.get(1), Some(b'*' | b'/')));
    escape_at_opt(w, c, first, brace)
}

fn text_at<'t>(nodes: &[N<'t>], at: usize) -> Option<N<'t>> {
    nodes.get(at).copied().filter(|n| ty(n) == "text")
}

fn escape_after<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(node) = text_at(es, i + 1) else { return false };
    if !escape_at(w, c, node, 0) { return false; }
    c.behind.insert((id(node), 0));
    true
}

fn escape_inside<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let t = es
        .get(i)
        .copied()
        .filter(|e| has(e, "children"))
        .and_then(|e| last_text(Some(e)));
    let closer = es.get(i).is_some_and(|&e| closing_mark(ty(e)).is_some());
    escape_end_before(w, c, t, true, closer)
}

fn escape_closer_before_brace<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let (Some(&e), Some(&next)) = (es.get(i), es.get(i + 1)) else {
        return false;
    };
    if ty(next) != "text" || !text(next).starts_with('}') {
        return false;
    }
    if !last_text(Some(e)).is_some_and(|t| text(t).contains('{')) {
        return false;
    }
    escape_in_content(w, c, e)
}

const RESPELL_STEPS: usize = 19;
const CONTENT_OPENER_STEP: usize = 4;

fn respell_step<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    step: usize,
    attempt: &mut Attempt<'t>,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    match step {
        0 | 12 => escape_before(w, c, es, i),
        1 => escape_content_start(w, c, e),
        2 => escape_footnote_brace(w, c, e),
        3 => escape_content_construct(w, c, e),
        CONTENT_OPENER_STEP => escape_content_opener(w, c, e),
        5 => escape_across_closer(w, c, es, i),
        6 | 13 => escape_inside(w, c, es, i),
        7 => escape_closer_before_brace(w, c, es, i),
        8 => {
            (text_at(es, i + 1).is_some_and(|n| text(n).starts_with(']'))
                && escape_text_note(w, c, es.get(..i).unwrap_or(&[])))
                || escape_after(w, c, es, i)
        }
        9 => escape_content_line(w, c, e),
        18 => escape_attribute_key(w, c, es.get(i..).unwrap_or(&[])),
        _ => late_respell_step(w, c, es.get(..i).unwrap_or(&[]), e, step, attempt),
    }
}

fn late_respell_step<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    e: N<'t>,
    step: usize,
    attempt: &mut Attempt<'t>,
) -> bool {
    match step {
        10 => escape_owner_mark(w, c, e),
        11 => {
            if !has_other_form(w, c, e) {
                return false;
            }
            for (n, at) in attempt.escapes.drain(..) {
                c.retracted.push((n, at));
                mark(c, n, at, false);
            }
            change_form(c, e);
            true
        }
        14 => escape_in_content(w, c, e),
        15 => escape_lone_bracket(w, c, e),
        16 => escape_text_note(w, c, es),
        17 => escape_key_caret(w, c, e),
        _ => false,
    }
}

/// C2-W-125 case nine: the braced opener of `es[0]` reads as the key of a valid attribute block (C2-I-043). A key
/// that starts with `_` is valid only with a value (C2-I-031), so the `=` behind the key characters of the content
/// takes the backslash: an underline of `=.` is `{_\=._}`, of `a-b=c` is `{_a-b\=c_}`.
fn escape_attribute_key<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>]) -> bool {
    let Some(first) = es
        .first()
        .and_then(|e| children(e).first())
        .filter(|f| ty(f) == "text")
    else {
        return false;
    };
    let b = text(first).as_bytes();
    let Some(equals) = b.iter().position(|&x| !crate::attr::name_char(x)) else {
        return false;
    };
    if b.get(equals) != Some(&b'=') {
        return false;
    }
    let spelled = write_inlines(w, es, c.flags);
    spelled.starts_with('{')
        && crate::attr::parse_block(&spelled, 0).is_some()
        && escape_at(w, c, first, equals)
}

fn take_attempt<'t>(w: &mut Writer<'t>, n: usize) -> Attempt<'t> {
    let prior = w.sp.attempts.remove(&n);
    if let Some(journal) = w.attempts_journal.as_mut() {
        journal.push((n, prior.clone()));
    }
    prior.unwrap_or_default()
}

/// The node `es[i]` did not read back: the ways to make it form are tried one per round.
fn respell<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if lost_or_split(w, e) {
        return false;
    }
    let mut attempt = take_attempt(w, id(e));
    let before = c.escapes.len();
    while attempt.step < RESPELL_STEPS {
        let step = attempt.step;
        attempt.step += 1;
        if !respell_step(w, c, es, i, step, &mut attempt) {
            continue;
        }
        // C2-W-125: a brace is case one, tried before the case an earlier step placed in the same text.
        if step != 11 {
            let new = c.escapes.get(before..).unwrap_or(&[]);
            let braces: Vec<usize> = new
                .iter()
                .filter(|&&(n, at)| text(n).as_bytes().get(at) == Some(&b'{'))
                .map(|&(n, _)| id(n))
                .collect();
            for &(n, at) in &attempt.escapes {
                if braces.contains(&id(n))
                    && text(n).as_bytes().get(at) != Some(&b'{')
                    && is_escaped(w, c, n, at)
                {
                    c.ousted.push((n, at));
                }
            }
        }
        for &escape in c.escapes.get(before..).unwrap_or(&[]) {
            attempt.escapes.push(escape);
            if step != 15 && step != CONTENT_OPENER_STEP {
                c.trials.push(escape);
            }
        }
        // A deferred escape can leave another opener for the next round.
        if step == CONTENT_OPENER_STEP {
            attempt.step -= 1;
        }
        w.sp.attempts.insert(id(e), attempt);
        return true;
    }
    w.sp.attempts.insert(id(e), attempt);
    c.losses.push((e, None));
    false
}

fn texts_below(node: V<'_>) -> Vec<V<'_>> {
    let mut out = Vec::new();
    for c in children(node) {
        if ty(c) == "text" {
            out.push(c);
        } else {
            out.extend(texts_below(c));
        }
    }
    out
}

fn holds_ruby(node: V<'_>) -> bool {
    children(node)
        .iter()
        .any(|c| ty(c) == "ruby" || holds_ruby(c))
}

/// `texts_below` with ruby pair text too, which only brackets reach (C2-A-175).
fn written_texts_below(node: V<'_>) -> Vec<V<'_>> {
    if ty(node) != "ruby" && !holds_ruby(node) {
        return texts_below(node);
    }
    let mut out = Vec::new();
    for c in written_inlines(node) {
        if ty(c) == "text" {
            out.push(c);
        } else {
            out.extend(written_texts_below(c));
        }
    }
    out
}

/// C2-I-089, C2-W-125: a text `^[` before the node that reads as a note closing only through a caret
/// pair in it is text, and its caret pairs are ordinary brackets, so the node in its span does not
/// form. Its bracket takes the backslash (C2-W-090); escaping one can make the next `^[` such a note,
/// so each of them takes one.
fn escape_text_note<'t>(w: &Writer<'t>, c: &mut Check<'t>, before: &[N<'t>]) -> bool {
    let base = before.as_ptr() as usize;
    let from = c.note_scan.map_or(0, |(nodes, end, retracted)| {
        if nodes == base && end <= before.len() && retracted == c.retracted.len() {
            end
        } else {
            0
        }
    });
    let mut asked = false;
    for &t in before.iter().skip(from) {
        if ty(t) != "text" {
            continue;
        }
        let b = text(t).as_bytes();
        for at in 0..b.len().saturating_sub(1) {
            if b.get(at..at + 2) == Some(b"^[")
                && !is_escaped(w, c, t, at)
                && !is_escaped(w, c, t, at + 1)
            {
                asked |= escape_at(w, c, t, at + 1);
            }
        }
    }
    c.note_scan = Some((base, before.len(), c.retracted.len()));
    asked
}

/// C2-W-125 case five: the leading caret of a reference whose key is its content is written bare,
/// and takes the backslash only where the bare caret keeps the link from forming.
fn escape_key_caret<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if ty(e) != "link" || c.flags & IN_NOTE != 0 || !key_is_content(e) {
        return false;
    }
    children(e).first().is_some_and(|f| {
        ty(f) == "text"
            && text(f).starts_with('^')
            && !is_escaped(w, c, f, 0)
            && escape_at(w, c, f, 0)
    })
}

/// carve#6331: an opener `{^` in superscript text mixed with other content can take the superscript's closer.
fn escape_content_opener<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if ty(e) != "superscript" || !has(e, "children") {
        return false;
    }
    let mut found = false;
    for child in children(e) {
        // A run made entirely of openers follows the ordinary repair and budget rule.
        if ty(child) != "text" || text(child).bytes().all(|b| b == b'{' || b == b'^') {
            continue;
        }
        let b = text(child).as_bytes();
        for at in 0..b.len().saturating_sub(1) {
            if b.get(at..at + 2) == Some(b"{^") {
                found |= escape_at(w, c, child, at);
            }
        }
    }
    found
}

fn escape_lone_bracket<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if !matches!(ty(e), "span" | "inline_footnote" | "inline_extension") || !has(e, "children") {
        return false;
    }
    !lone_brackets(w, c, e).is_empty() || escape_mark(w, c, &refs(children(e)), 0, 0, b'[')
}

/// C2-W-125 case five: escapes each bracket of the content of `e` without a partner there, the `[` that
/// reads the node on and the `]` that ends it early. Returns the escapes, each with whether it stands
/// inside a mark of the content.
pub(super) fn lone_brackets<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> Vec<(N<'t>, usize, bool)> {
    let mut lone = scan_lone_brackets(w, c, e);
    lone.retain(|&(t, at, _)| escape_at(w, c, t, at));
    lone
}

fn has_lone_bracket(w: &Writer<'_>, c: &Check<'_>, e: V<'_>) -> bool {
    !scan_lone_brackets(w, c, e).is_empty()
}

fn scan_lone_brackets<'t>(w: &Writer<'_>, c: &Check<'_>, e: N<'t>) -> Vec<(N<'t>, usize, bool)> {
    let mut open: Vec<(N<'t>, usize, bool)> = Vec::new();
    let mut lone: Vec<(N<'t>, usize, bool)> = Vec::new();
    let mut content: Vec<(N<'t>, bool)> = children(e).iter().rev().map(|n| (n, false)).collect();
    while let Some((n, nested)) = content.pop() {
        if ty(n) == "text" {
            for (at, &b) in text(n).as_bytes().iter().enumerate() {
                if (b != b'[' && b != b']') || is_escaped(w, c, n, at) {
                    continue;
                }
                if b == b'[' {
                    open.push((n, at, nested));
                } else if open.pop().is_none() {
                    lone.push((n, at, nested));
                }
            }
        } else if closing_mark(ty(n)) != Some(b']') {
            if ty(n) == "ruby" {
                content.extend(written_inlines(n).into_iter().rev().map(|k| (k, true)));
            } else {
                content.extend(children(n).iter().rev().map(|k| (k, true)));
            }
        }
    }
    lone.extend(open);
    lone
}

fn has_attribute_opener(value: &str) -> bool {
    value.as_bytes().windows(2).any(|pair| {
        matches!(pair, [b'{', next] if next.is_ascii_alphanumeric() || b"_.#:".contains(next))
    })
}

/// Place the bracket escapes that a bracketed node needs to keep its own
/// closer before probing nested content. At the inline depth cap, an opener is
/// text and cannot consume the closer (C2-I-118).
pub fn seed_lone_brackets<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> bool {
    let mut pending: Vec<N<'t>> = group.iter().collect();
    let mut bracketed = Vec::new();
    while let Some(node) = pending.pop() {
        // Pair, note and attribute-block repairs choose escapes by round. Their
        // spelling can depend on when a bracket was escaped.
        match ty(node) {
            "emphasis" | "strong" => return false,
            "text"
                if text(node).contains(['*', '/'])
                    || text(node).contains("^[")
                    || has_attribute_opener(text(node)) =>
            {
                return false;
            }
            "span" | "inline_footnote" | "inline_extension" => bracketed.push(node),
            _ => {}
        }
        super::node::for_each_slot(node, false, &mut |kids, _, _| {
            pending.extend(kids.iter());
        });
    }
    if bracketed.is_empty() {
        return false;
    }
    seed_below_cap(w, group)
}

/// The reader's depth cap (C2-I-118).
const SEED_CAP: usize = crate::tables::INLINE_DEPTH;

/// One inline level of [`seed_below_cap`]: its nodes, the next one, the reader's stack below the level, and the
/// stack entries its text took so far (`[` a later `]` pops, braced openers that stay).
struct SeedLevel<'t> {
    kids: Arr<'t>,
    next: usize,
    below: Option<usize>,
    brackets: usize,
    braced: usize,
}

impl<'t> SeedLevel<'t> {
    fn new(kids: Arr<'t>, below: Option<usize>) -> Self {
        Self {
            kids,
            next: 0,
            below,
            brackets: 0,
            braced: 0,
        }
    }

    /// The stack entries the bare brackets and braced openers of the text node `n` take, `below` under the level.
    fn take_text(&mut self, w: &Writer<'t>, c: &Check<'t>, n: N<'t>, below: usize) {
        let b = text(n).as_bytes();
        // Adjacent text nodes are written as one run, so a braced mark may start the next one.
        let after = self
            .kids
            .get(self.next)
            .filter(|k| ty(*k) == "text")
            .and_then(|k| text(k).as_bytes().first().copied());
        let braced = |at: usize| {
            b.get(at + 1).copied().or(after).is_some_and(|m| {
                crate::tables::WRITER_BRACED_CLOSER_MARKS
                    .as_bytes()
                    .contains(&m)
            })
        };
        for (at, &x) in b.iter().enumerate() {
            if !matches!(x, b'[' | b']' | b'{') || is_escaped(w, c, n, at) {
                continue;
            }
            let room = below + self.brackets + self.braced < SEED_CAP;
            match x {
                b'[' if room => self.brackets += 1,
                b']' => self.brackets = self.brackets.saturating_sub(1),
                b'{' if room && braced(at) => self.braced += 1,
                _ => {}
            }
        }
    }
}

/// C2-I-118: the reader's stack also holds the unclosed `[` and braced openers of the text before a node, so the
/// content of a bracketed node is past the cap where they fill it, and its lone brackets need no backslash. The
/// walk follows source order and seeds each node as it reaches it, so its content reads those seeds.
fn seed_below_cap<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> bool {
    let c = Check::default();
    let mut levels = vec![SeedLevel::new(group, None)];
    let mut changed = false;
    while let Some(level) = levels.last_mut() {
        let Some(n) = level.kids.get(level.next) else {
            levels.pop();
            continue;
        };
        level.next += 1;
        if let Some(below) = level.below
            && ty(n) == "text"
        {
            level.take_text(w, &c, n, below);
            continue;
        }
        let inner = match level.below {
            Some(below) => Some(below + level.brackets + level.braced + 1),
            None => is_inline_parent(n).then_some(0),
        };
        if inner.is_some_and(|d| d > 0 && d < SEED_CAP)
            && matches!(ty(n), "span" | "inline_footnote" | "inline_extension")
            && !text_brackets_reach_cap(n)
        {
            for (text, at, _) in scan_lone_brackets(w, &c, n) {
                changed |=
                    w.sp.escapes
                        .get(&id(text))
                        .is_none_or(|offsets| offsets.binary_search(&at).is_err());
                w.add_escape(text, at);
            }
        }
        let mut slots = Vec::new();
        super::node::for_each_slot(n, true, &mut |kids, _, _| slots.push(kids));
        levels.extend(
            slots
                .into_iter()
                .rev()
                .map(|kids| SeedLevel::new(kids, inner)),
        );
    }
    changed
}

/// C2-I-118: a text run at the bracket depth cap is settled by readback rounds.
fn text_brackets_reach_cap(node: V<'_>) -> bool {
    let mut count = 0;
    for n in children(node) {
        if ty(n) == "text" {
            count += text(n).bytes().filter(|&b| b == b'[').count();
            if count >= SEED_CAP {
                return true;
            }
        }
    }
    false
}

/// C2-W-125 case eight: a text `^[` stays bare before a later link whose text starts with a caret, so the `]`
/// that closed it early takes the backslash before the first write. A collapsed or shortcut reference spells its
/// caret through its key and is left to the rounds.
pub fn seed_text_note_closers<'t>(w: &mut Writer<'t>, group: Arr<'t>) {
    let mut found = Vec::new();
    let mut links = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(node) = pending.pop() {
        super::node::for_each_slot(node, false, &mut |kids, _, _| {
            scan_text_note_closers(w, kids, &mut found, &mut links);
            pending.extend(kids.iter());
        });
    }
    for (n, at) in found {
        w.add_escape(n, at);
    }
    w.case_eight_links.extend(links.into_iter().map(id));
}

/// Whether a link below `doc` has text that starts with a caret.
pub fn holds_caret_link(doc: V<'_>) -> bool {
    // An arena tree is walked through its typed slots: the generic slot walk costs a share of every `fmt`.
    let typed = match doc {
        V::Doc(d) => typed_caret_links(d.children.iter()),
        V::Node(n) => typed_caret_link(n),
        _ => None,
    };
    if let Some(found) = typed {
        return found;
    }
    let mut nodes = Vec::new();
    super::node::descendants(doc, &mut nodes);
    nodes
        .into_iter()
        .any(|n| ty(n) == "link" && super::inline::leading_caret(n))
}

/// [`super::inline::leading_caret`] of every link below `n`, on the typed tree; `None` where no caret link was
/// found and a JSON slot (a citation locator, extension slots) holds nodes the typed children do not reach.
fn typed_caret_link(n: &crate::ast::Node<'_>) -> Option<bool> {
    use crate::ast::Node;
    match n {
        Node::Link(l) if caret_text(l.children) => return Some(true),
        Node::Text(_) => return Some(false),
        _ => {}
    }
    let (mut found, mut json) = (false, false);
    n.for_each_child(&mut |c| {
        if !found {
            match typed_caret_link(c) {
                Some(true) => found = true,
                None => json = true,
                Some(false) => {}
            }
        }
    });
    if found {
        return Some(true);
    }
    json |= matches!(n, Node::Citation(c) if c.locator.is_some())
        || matches!(n, Node::BlockExtension(e) if e.slots.is_some())
        || matches!(n, Node::InlineExtension(e) if e.slots.is_some());
    (!json).then_some(false)
}

/// [`super::inline::leading_caret`] of a link holding `kids`.
fn caret_text(kids: &[crate::ast::Node<'_>]) -> bool {
    matches!(kids.first(), Some(crate::ast::Node::Text(t)) if t.value.strip_prefix('^').is_some_and(|rest| {
        rest.chars().next().map_or(kids.len() == 1, char::is_whitespace)
    }))
}

fn typed_caret_links<'a>(nodes: impl Iterator<Item = &'a crate::ast::Node<'a>>) -> Option<bool> {
    let mut json = false;
    for n in nodes {
        match typed_caret_link(n) {
            Some(true) => return Some(true),
            None => json = true,
            Some(false) => {}
        }
    }
    (!json).then_some(false)
}

fn scan_text_note_closers<'t>(
    w: &Writer<'_>,
    kids: Arr<'t>,
    found: &mut Vec<(N<'t>, usize)>,
    links: &mut Vec<N<'t>>,
) {
    if !kids
        .iter()
        .any(|k| ty(k) == "link" && super::inline::leading_caret(k))
    {
        return;
    }
    // With its closers escaped the note stays open, so each `]` at its own depth closes it early.
    let mut depth = 0usize;
    let mut closers = Vec::new();
    for k in kids {
        if ty(k) == "text" {
            scan_note_text(k, &mut depth, &mut closers);
        } else if ty(k) == "link"
            && super::inline::leading_caret(k)
            && !matches!(s(k, "refForm"), Some("collapsed" | "shortcut"))
            && bare_authored_caret(w, k)
            && !closers.is_empty()
        {
            found.append(&mut closers);
            links.push(k);
            depth = 0;
        } else if !is_break(Some(k)) {
            // Another node between the closer and the link leaves case eight to the rounds.
            closers.clear();
            depth = 0;
        }
    }
}

/// C2-W-075: a reference written as it was authored keeps its caret as spelled, so only a bare one takes case eight.
fn bare_authored_caret(w: &Writer<'_>, link: V<'_>) -> bool {
    w.recorded_raw(link).is_none_or(|raw| raw.starts_with("[^"))
}

/// Walks one text node of `scan_text_note_closers`: `depth` counts the brackets of an open `^[`, and each `]` at
/// depth one is a closer.
fn scan_note_text<'t>(k: N<'t>, depth: &mut usize, closers: &mut Vec<(N<'t>, usize)>) {
    let b = text(k).as_bytes();
    let mut at = 0;
    while at < b.len() {
        if *depth == 0 && b.get(at..at + 2) == Some(b"^[") {
            *depth = 1;
            closers.clear();
            at += 1;
        } else if *depth > 0 && b.get(at) == Some(&b'[') {
            *depth += 1;
        } else if *depth == 1 && b.get(at) == Some(&b']') {
            closers.push((k, at));
        } else if *depth > 1 && b.get(at) == Some(&b']') {
            *depth -= 1;
        }
        at += 1;
    }
}

/// The first write of a group of one paragraph places the backslashes the rounds would reach there, where no other
/// repair runs in the paragraph (C2-W-091 keeps a backslash an earlier round placed). Called on the first round of a
/// pass; the result tells the writes of the pass to place the backslash of case nine.
pub fn seed_group<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> bool {
    let Some(paragraph) = group.first().filter(|p| ty(*p) == "paragraph") else {
        return false;
    };
    let kids = children(paragraph);
    let (mut links, mut names, mut braced) = (false, false, false);
    for k in kids {
        match ty(k) {
            "link" => links = true,
            "tag" | "mention" => names = true,
            "underline" | "delete" => braced = true,
            _ => {}
        }
    }
    if links && w.link_keys.is_empty() {
        seed_link_closers(w, kids);
    }
    if names {
        seed_lengtheners(w, kids);
    }
    braced && quiet_braced(kids)
}

/// C2-W-125 case five, C2-W-088: in a paragraph whose only brackets of text are plain `[` and the one `]` of the
/// text of inline links, the first write places what the rounds would: the backslash on each such `]`, and where a
/// text `[` stands before such a link, which the bare link closer would take, on every text `[` of the paragraph.
fn seed_link_closers<'t>(w: &mut Writer<'t>, kids: Arr<'t>) {
    if !kids
        .iter()
        .any(|k| ty(k) == "link" && text(children(k).first().unwrap_or(k)).contains(']'))
    {
        return;
    }
    let mut closers: Vec<(N<'t>, usize)> = Vec::new();
    let mut openers: Vec<(N<'t>, usize)> = Vec::new();
    let mut below = false;
    let mut plain = true;
    for (i, k) in kids.iter().enumerate() {
        match ty(k) {
            "text" => match plain_openers(k, i == 0) {
                Some(at) => openers.extend(at.into_iter().map(|a| (k, a))),
                None => plain = false,
            },
            "link" => match lone_closer(k) {
                Some(Some(at)) => {
                    below |= !openers.is_empty();
                    closers.push((children(k).first().unwrap_or(k), at));
                }
                Some(None) => {}
                None => plain = false,
            },
            _ => plain &= !holds_bracket(k),
        }
        if !plain {
            break;
        }
    }
    if !plain {
        return;
    }
    if below {
        closers.extend(openers);
    }
    for (n, at) in closers {
        w.add_escape(n, at);
    }
}

/// C2-W-125 case six: in a paragraph of text, tags, mentions and smart punctuation whose text opens nothing but a
/// brace glued before a tag or a mention, a text whose first character such a node reads into its name takes the
/// backslash in the first write, where that backslash alone keeps the name. Up to [`MAX_SEEDED_NAMES`] of them,
/// so that the brace trials of the rounds stay retested.
fn seed_lengtheners<'t>(w: &mut Writer<'t>, kids: Arr<'t>) {
    let mut found = Vec::new();
    for (i, k) in kids.iter().enumerate() {
        match ty(k) {
            "tag" | "mention" | "smart_punctuation" => {}
            "text" => {
                let b = text(k).as_bytes();
                let glued = kids
                    .get(i + 1)
                    .is_some_and(|n| matches!(ty(n), "tag" | "mention"));
                let quiet = b.iter().enumerate().all(|(at, &x)| {
                    x.is_ascii_alphanumeric()
                        || b" .,_-}".contains(&x)
                        || (x == b'{' && glued && at + 1 == b.len())
                });
                if !quiet {
                    return;
                }
                if i > 0 && kids.get(i - 1).is_some_and(|n| lengthens(n, text(k))) {
                    found.push(k);
                }
            }
            _ => return,
        }
    }
    if found.len() > MAX_SEEDED_NAMES {
        return;
    }
    for n in found {
        w.add_escape(n, 0);
    }
}

const MAX_SEEDED_NAMES: usize = 4;

fn lengthens(node: V<'_>, next: &str) -> bool {
    let name = match ty(node) {
        "tag" => s(node, "name"),
        "mention" => s(node, "target"),
        _ => None,
    };
    let Some(name) = name.filter(|_| !has(node, "attrs")) else {
        return false;
    };
    if !next
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_punctuation)
    {
        return false;
    }
    let keeps = |joined: String| crate::inline::sigil_name(&joined, 0) == Some(name.len());
    !keeps(format!("{name}{next}")) && keeps(format!("{name}\\{next}"))
}

/// A paragraph with a braced underline or delete whose other text, inside emphasis and strong too, opens nothing.
fn quiet_braced(kids: Arr<'_>) -> bool {
    let quiet = |n: V<'_>| {
        ty(n) == "text"
            && text(n)
                .bytes()
                .all(|x| x.is_ascii_alphanumeric() || b" .,".contains(&x))
    };
    kids.iter().all(|k| match ty(k) {
        "underline" | "delete" => true,
        "strong" | "emphasis" => children(k).iter().all(quiet),
        _ => quiet(k),
    })
}

/// The offsets of the `[` of a text that holds no other bracket, each behind a space or at the start of the
/// paragraph; `None` where the text holds another bracket or a backslash.
fn plain_openers(n: V<'_>, first: bool) -> Option<Vec<usize>> {
    let b = text(n).as_bytes();
    if b.contains(&b']') || b.contains(&b'\\') {
        return None;
    }
    let mut out = Vec::new();
    for (at, &x) in b.iter().enumerate() {
        if x != b'[' {
            continue;
        }
        let spaced = at.checked_sub(1).map_or(first, |p| b.get(p) == Some(&b' '));
        if !spaced || matches!(b.get(at + 1), None | Some(b'^')) {
            return None;
        }
        out.push(at);
    }
    Some(out)
}

/// An inline link without attributes whose content is one text: `Some(Some(at))` where its only bracket is the
/// `]` at `at`, `Some(None)` where it holds none, `None` for any other link.
fn lone_closer(link: V<'_>) -> Option<Option<usize>> {
    let kids = children(link);
    let only = kids
        .first()
        .filter(|k| kids.len() == 1 && ty(k) == "text")?;
    if has(link, "attrs")
        || has(link, "key")
        || s(link, "href")
            .is_none_or(|h| h.is_empty() || h.contains(|c: char| "[](){}<>\\ ".contains(c)))
    {
        return None;
    }
    let b = text(only).as_bytes();
    if b.contains(&b'[') || b.contains(&b'\\') {
        return None;
    }
    let mut closers = b
        .iter()
        .enumerate()
        .filter(|(_, x)| **x == b']')
        .map(|(at, _)| at);
    let Some(at) = closers.next() else {
        return Some(None);
    };
    if closers.next().is_some()
        || b.first() == Some(&b'^')
        || matches!(b.get(at + 1), Some(b'[' | b'{'))
    {
        return None;
    }
    Some(Some(at))
}

fn holds_bracket(n: V<'_>) -> bool {
    if ty(n) == "text" {
        return text(n).contains(['[', ']']);
    }
    let mut kids = Vec::new();
    super::node::descendants(n, &mut kids);
    !matches!(ty(n), "strong" | "emphasis")
        || kids
            .iter()
            .any(|k| ty(*k) != "text" || text(*k).contains(['[', ']', '\\']))
}

fn content_flags(c: &Check<'_>, e: V<'_>) -> u32 {
    (c.flags & !AT_PAIRED_END)
        | match ty(e) {
            "emphasis" => IN_EMPHASIS | AT_PAIRED_END,
            "strong" => IN_STRONG | AT_PAIRED_END,
            "link" => IN_BRACKET,
            _ => 0,
        }
}

const MAX_PROBE_ROUNDS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Site {
    Content,
    Across,
}

/// What a probe takes over into the comparison of its round.
enum Takes<'t> {
    All,
    Across {
        closer: usize,
        word: usize,
        own: AddrSet<usize>,
        mark: Option<u8>,
        /// The probe reads note content without its sigil, where a caret pair opens a note (C2-I-089).
        note: bool,
    },
    #[allow(dead_code)]
    Never(std::marker::PhantomData<&'t ()>),
}

impl Takes<'_> {
    fn takes(&self, node: V<'_>, at: usize) -> bool {
        match self {
            Self::All => true,
            Self::Across {
                closer,
                word,
                own,
                mark,
                note,
            } => {
                id(node) != *closer
                    && id(node) != *word
                    && !(own.contains(&id(node))
                        && mark.is_some_and(|m| text(node).as_bytes().get(at) == Some(&m)))
                    && !(*note
                        && own.contains(&id(node))
                        && in_caret_pair(text(node).as_bytes(), at))
            }
            Self::Never(_) => false,
        }
    }
}

fn in_caret_pair(b: &[u8], at: usize) -> bool {
    let pair = |i: usize| matches!(b.get(i..i + 2), Some(b"^[" | b"[^"));
    pair(at) || at.checked_sub(1).is_some_and(pair)
}

fn node_state(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> Option<String> {
    let escapes = (ty(node) == "text")
        .then(|| w.sp.escapes.get(&id(node)))
        .flatten();
    let marks = (ty(node) == "text")
        .then(|| c.marks.get(&id(node)))
        .flatten();
    let form = w.forms.get(&id(node));
    let keys = w.sp.lost_keys.get(&id(node));
    let lost = w.is_lost(node);
    if escapes.is_none() && marks.is_none() && form.is_none() && keys.is_none() && !lost {
        return None;
    }
    let mut marks: Vec<(usize, bool)> = marks
        .map(|m| m.iter().map(|(a, b)| (*a, *b)).collect())
        .unwrap_or_default();
    marks.sort_unstable();
    Some(format!("{escapes:?}{marks:?}{form:?}{keys:?}{lost}"))
}

fn probe_key<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
) -> String {
    let mut key = format!(
        "{}{}|{flags}|{}|{:?}",
        u8::from(site == Site::Across),
        u8::from(w.kind_escapes),
        w.node_id(e),
        node_state(w, c, e)
    );
    for n in expected {
        let nid = w.node_id(n);
        key.push(',');
        key.push_str(&nid.to_string());
    }
    let mut pending: Vec<V<'_>> = expected.to_vec();
    while let Some(n) = pending.pop() {
        if ty(n) == "ruby" {
            pending.extend(written_inlines(n));
        } else {
            pending.extend(children(n));
        }
        if let Some(state) = node_state(w, c, n) {
            let nid = w.node_id(n);
            key.push(';');
            key.push_str(&nid.to_string());
            key.push(':');
            key.push_str(&state);
        }
    }
    key
}

fn probe_escapes<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
    takes: &Takes<'t>,
) -> Option<bool> {
    let mut order = Vec::new();
    let shape = probe_shape(w, c, e, expected, flags, site, takes, &mut order);
    if let Some((found, taken, asked)) = shape.as_ref().and_then(|k| w.probe_shapes.get(k)).cloned()
    {
        w.note_asked(asked);
        for (place, at) in taken {
            if let Some(&n) = order.get(place) {
                escape_at(w, c, n, at);
            }
        }
        return found;
    }
    let key = probe_key(w, c, e, expected, flags, site);
    if let Some(known) = w.probes.get(&key).cloned() {
        w.note_asked(known.asked);
        for (n, at) in known.taken {
            escape_at(w, c, n, at);
        }
        return known.found;
    }
    let before = c.escapes.len();
    let outer = w.take_asked();
    let found = run_probe(w, c, e, expected, flags, takes);
    let asked = w.take_asked();
    w.note_asked(outer);
    w.note_asked(asked);
    if !exhausted(w) {
        let escapes = c.escapes.get(before..).unwrap_or(&[]).to_vec();
        if let Some(shape) = shape {
            let places: AddrMap<usize, usize> =
                order.iter().enumerate().map(|(p, n)| (id(n), p)).collect();
            let taken: Option<Vec<(usize, usize)>> = escapes
                .iter()
                .map(|&(n, at)| places.get(&id(n)).map(|&p| (p, at)))
                .collect();
            if let Some(taken) = taken {
                w.probe_shapes.insert(shape, (found, taken, asked));
            }
        }
        w.probes.insert(
            key,
            ProbeResult {
                found,
                taken: escapes,
                asked,
            },
        );
    }
    found
}

/// Inline types whose write and comparison read nothing but their own fields and repair state.
const SHAPED: &[&str] = &[
    "text",
    "soft_break",
    "emphasis",
    "strong",
    "underline",
    "highlight",
    "superscript",
    "subscript",
    "insert",
    "delete",
    "strike",
];

/// A probe reads only the inlines it writes: two probes of inlines alike in fields and repair state, and
/// in the place of the node `e` and of what `takes` keeps, give the same escapes at the same places.
/// `None` where a node of another type takes part; `order` the nodes by place.
#[allow(clippy::too_many_arguments)]
fn probe_shape<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
    takes: &Takes<'t>,
    order: &mut Vec<N<'t>>,
) -> Option<String> {
    if !SHAPED.contains(&ty(e)) {
        return None;
    }
    let mut key = format!(
        "{}{}{}{}|{flags}|{}|{:?}|{:?}|",
        u8::from(site == Site::Across),
        u8::from(w.kind_escapes),
        u8::from(w.closer_kinds),
        u8::from(w.whole_trials),
        ty(e),
        w.open_above.get(&id(e)),
        node_state(w, c, e),
    );
    for n in expected {
        shape_into(w, c, *n, &mut key, order)?;
    }
    if let Takes::Across {
        closer,
        word,
        own,
        mark,
        note,
    } = takes
    {
        let place = |n: usize| order.iter().position(|o| id(o) == n);
        let mut own: Vec<Option<usize>> = own.iter().map(|&n| place(n)).collect();
        own.sort_unstable();
        let _ = write!(
            key,
            "|{:?}{:?}{own:?}{mark:?}{note}",
            place(*closer),
            place(*word)
        );
    }
    Some(key)
}

fn shape_into<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    n: N<'t>,
    key: &mut String,
    order: &mut Vec<N<'t>>,
) -> Option<()> {
    if !SHAPED.contains(&ty(n)) {
        return None;
    }
    order.push(n);
    key.push('(');
    let mut kids = Vec::new();
    let mut plain = true;
    n.each(&mut |field, value| match field {
        "pos" => {}
        "children" => kids.extend(children(n)),
        _ if value.is_container() => plain = false,
        _ => {
            key.push_str(field);
            if let Some(s) = value.as_str() {
                let _ = write!(key, "={}:{s};", s.len());
            } else {
                let _ = write!(key, "={value};");
            }
        }
    });
    if !plain {
        return None;
    }
    if let Some(state) = node_state(w, c, n) {
        key.push_str(&state);
    }
    key.push('|');
    if let Some(open) = w.open_above.get(&id(n)) {
        let _ = write!(key, "{open}");
    }
    if let Some(fact) = w.fact(n) {
        let _ = write!(key, "{fact:?}");
    }
    for k in kids {
        shape_into(w, c, k, key, order)?;
    }
    key.push(')');
    Some(())
}

fn probe_spelling<'t>(w: &Writer<'t>, expected: &[N<'t>]) -> Spelling<'t> {
    let mut escapes = AddrMap::default();
    for n in expected {
        let texts = if ty(n) == "text" {
            vec![*n]
        } else {
            texts_below(*n)
        };
        for t in texts {
            if let Some(own) = w.sp.escapes.get(&id(t)) {
                escapes.insert(id(t), own.clone());
            }
        }
    }
    Spelling {
        escapes,
        attempts: AddrMap::default(),
        losses: Vec::new(),
        lost: w.sp.lost.clone(),
        lost_keys: w.sp.lost_keys.clone(),
    }
}

fn run_probe<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
) -> Option<bool> {
    let mut probe = probe_spelling(w, expected);
    let mut found = false;
    let mut chains = ProbeChains::default();
    let mut chain_eligible = None;
    let mut kinds = ProbeKinds {
        blocks: None,
        partners: None,
    };
    let mut round = 0;
    while round < MAX_PROBE_ROUNDS {
        if exhausted(w) {
            return Some(found);
        }
        std::mem::swap(&mut w.sp, &mut probe);
        let result = probe_round(w, e, expected, flags, &mut kinds);
        std::mem::swap(&mut w.sp, &mut probe);
        let Some((asked, lossy, ousted, pure)) = result else {
            return if round == 0 { None } else { Some(found) };
        };
        let placed: Vec<(N<'t>, usize)> = asked
            .into_iter()
            .filter(|&(n, at)| takes.takes(n, at) && escape_at(w, c, n, at))
            .collect();
        if placed.is_empty() && lossy {
            return if round == 0 { None } else { Some(found) };
        }
        if placed.is_empty() {
            return Some(found);
        }
        found = true;
        add_round_probe_escapes(&mut probe, &placed);
        if !ousted.is_empty() {
            oust(w, c, &mut probe, &ousted, (e, expected, flags), &mut kinds);
        }
        if let Some(only) = chain_probe_step(pure, &ousted, &placed, expected, &mut chain_eligible)
        {
            round += advance_probe_chain(
                w,
                c,
                &mut probe,
                e,
                expected,
                flags,
                takes,
                &mut chains,
                only,
                MAX_PROBE_ROUNDS - round - 1,
            );
        } else {
            chains = ProbeChains::default();
        }
        round += 1;
    }
    Some(found)
}

fn chain_probe_step<'t>(
    pure: bool,
    ousted: &[Bracket<'t>],
    placed: &[Bracket<'t>],
    expected: &[N<'t>],
    eligible: &mut Option<bool>,
) -> Option<Bracket<'t>> {
    if pure
        && ousted.is_empty()
        && placed.len() == 1
        && *eligible
            .get_or_insert_with(|| expected.iter().all(|&n| matches!(ty(n), "text" | "code")))
    {
        placed.first().copied()
    } else {
        None
    }
}

/// One sort per node and round, so several escapes on one node stay linear.
fn add_round_probe_escapes(probe: &mut Spelling<'_>, placed: &[(N<'_>, usize)]) {
    if let [(node, at)] = placed {
        let list = probe.escapes.entry(id(*node)).or_default();
        list.push(*at);
        #[cfg(test)]
        super::PROBE_SORTED.with(|c| c.set(c.get() + list.len()));
        list.sort_unstable();
        return;
    }
    let mut touched: AddrSet<usize> = AddrSet::default();
    for &(n, at) in placed {
        probe.escapes.entry(id(n)).or_default().push(at);
        touched.insert(id(n));
    }
    for n in touched {
        if let Some(list) = probe.escapes.get_mut(&n) {
            #[cfg(test)]
            super::PROBE_SORTED.with(|c| c.set(c.get() + list.len()));
            list.sort_unstable();
        }
    }
}

/// C2-W-125: the escapes in `ousted` come out of the probe and of `c` where the probed inlines read
/// back without them, the brace of case one alone giving the tree.
fn oust<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    ousted: &[(N<'t>, usize)],
    (e, expected, flags): (N<'t>, &[N<'t>], u32),
    kinds: &mut ProbeKinds<'t>,
) {
    std::mem::swap(&mut w.sp, probe);
    let base = probe_round(w, e, expected, flags, kinds);
    std::mem::swap(&mut w.sp, probe);
    let Some((_, base_lossy, _, _)) = base else {
        return;
    };
    let placed = probe.escapes.clone();
    for &(n, at) in ousted {
        if let Some(list) = probe.escapes.get_mut(&id(n)) {
            list.retain(|&x| x != at);
        }
    }
    std::mem::swap(&mut w.sp, probe);
    let result = probe_round(w, e, expected, flags, kinds);
    std::mem::swap(&mut w.sp, probe);
    if !result.is_some_and(|(asked, lossy, _, _)| asked.is_empty() && (!lossy || base_lossy)) {
        probe.escapes = placed;
        return;
    }
    for &(n, at) in ousted {
        if !c.drop_escape(id(n), at) && w.escapes_of(n).contains(&at) {
            c.retracted.push((n, at));
        }
        mark(c, n, at, false);
    }
}

/// The kind blocks and bracket partners of the probed inlines, kept across the rounds of one probe.
struct ProbeKinds<'t> {
    blocks: Option<KindBlocks<'t>>,
    partners: Option<Partners<'t>>,
}

type Bracket<'t> = (N<'t>, usize);

#[derive(Default)]
struct ProbeChains<'t> {
    backward: Vec<Bracket<'t>>,
    forward: Vec<Bracket<'t>>,
}

/// Text openers that a freed closer could reach, nearest first.
fn openers_before<'t>(
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    only: Bracket<'t>,
) -> Vec<Bracket<'t>> {
    let Some(index) = expected.iter().position(|n| id(*n) == id(only.0)) else {
        return Vec::new();
    };
    let mut openers = Vec::new();
    let mut depth = 0;
    for &node in expected.iter().take(index + 1).rev() {
        if ty(node) != "text" {
            continue;
        }
        let bytes = text(node).as_bytes();
        let end = if id(node) == id(only.0) {
            only.1
        } else {
            bytes.len()
        };
        let mut escaped = probe
            .escapes
            .get(&id(node))
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .rev()
            .peekable();
        for at in (0..end).rev() {
            while escaped.peek().is_some_and(|&&skip| skip > at) {
                escaped.next();
            }
            if escaped.peek().is_some_and(|&&skip| skip == at) {
                escaped.next();
                continue;
            }
            match bytes.get(at) {
                Some(b']') => depth += 1,
                Some(b'[') if depth > 0 => depth -= 1,
                Some(b'[') => openers.push((node, at)),
                _ => {}
            }
        }
    }
    openers
}

/// The group's unmatched text brackets before one just escaped, in source order reversed.
pub fn group_openers_before<'t>(
    w: &Writer<'t>,
    group: Arr<'t>,
    only: (N<'t>, usize),
) -> Vec<(N<'t>, usize)> {
    let mut pending: Vec<N<'t>> = group.iter().rev().collect();
    let mut texts = Vec::new();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            texts.push(node);
            if id(node) == id(only.0) {
                break;
            }
        }
        let mut slots = Vec::new();
        super::node::for_each_slot(node, true, &mut |kids, _, _| slots.extend(kids.iter()));
        pending.extend(slots.into_iter().rev());
    }
    if texts.last().is_none_or(|&n| id(n) != id(only.0)) {
        return Vec::new();
    }
    scan_group_openers(w, &texts, only)
}

const MAX_CHAIN_PERIOD: usize = 4;

/// The escapes that continue `steps` where each position in a period keeps its text-node and character shift.
pub fn periodic_chain_openers<'t>(
    w: &Writer<'t>,
    group: Arr<'t>,
    steps: &[(N<'t>, usize)],
) -> Vec<(N<'t>, usize)> {
    if steps.len() < 3 {
        return Vec::new();
    }
    let mut pending: Vec<N<'t>> = group.iter().rev().collect();
    let mut texts = Vec::new();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            texts.push(node);
        }
        let mut slots = Vec::new();
        super::node::for_each_slot(node, true, &mut |kids, _, _| slots.extend(kids.iter()));
        pending.extend(slots.into_iter().rev());
    }
    let index: AddrMap<usize, usize> = texts.iter().enumerate().map(|(i, &n)| (id(n), i)).collect();
    let Some(keyed) = steps
        .iter()
        .map(|&(node, at)| index.get(&id(node)).map(|&i| (i, at)))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    (1..=MAX_CHAIN_PERIOD)
        .find_map(|period| chain_shifts(&keyed, period).map(|shifts| (period, shifts)))
        .map_or_else(Vec::new, |(period, shifts)| {
            extend_chain(w, &texts, keyed, period, &shifts)
        })
}

/// Each position's shift over two complete periods, with no stationary step.
fn chain_shifts(keyed: &[(usize, usize)], period: usize) -> Option<Vec<(isize, isize)>> {
    let start = keyed.len().checked_sub(period)?;
    if start < 2 * period {
        return None;
    }
    let mut shifts = Vec::with_capacity(period);
    for slot in 0..period {
        let shift = chain_shift(keyed, start + slot, start + slot - period)?;
        if shift == (0, 0) {
            return None;
        }
        shifts.push(shift);
    }
    for slot in 0..period {
        if chain_shift(keyed, start + slot - period, start + slot - 2 * period)?
            != *shifts.get(slot)?
        {
            return None;
        }
    }
    Some(shifts)
}

fn chain_shift(keyed: &[(usize, usize)], here: usize, prior: usize) -> Option<(isize, isize)> {
    let here = keyed.get(here)?;
    let prior = keyed.get(prior)?;
    let difference = |a: usize, b: usize| {
        isize::try_from(a)
            .ok()?
            .checked_sub(isize::try_from(b).ok()?)
    };
    Some((difference(here.0, prior.0)?, difference(here.1, prior.1)?))
}

fn extend_chain<'t>(
    w: &Writer<'t>,
    texts: &[N<'t>],
    mut keyed: Vec<(usize, usize)>,
    period: usize,
    shifts: &[(isize, isize)],
) -> Vec<(N<'t>, usize)> {
    let mut next = Vec::new();
    let mut taken: HashSet<(usize, usize)> = keyed.iter().copied().collect();
    while let Some(&(from, at)) = keyed.get(keyed.len() - period) {
        let Some(&shift) = shifts.get(next.len() % period) else {
            break;
        };
        let (Some(index), Some(offset)) = (
            from.checked_add_signed(shift.0),
            at.checked_add_signed(shift.1),
        ) else {
            break;
        };
        let (Some(&node), Some(&analog)) = (texts.get(index), texts.get(from)) else {
            break;
        };
        let byte = text(analog).as_bytes().get(at);
        if byte.is_none()
            || text(node).as_bytes().get(offset) != byte
            || w.escapes_of(node).contains(&offset)
            || !taken.insert((index, offset))
        {
            break;
        }
        keyed.push((index, offset));
        next.push((node, offset));
    }
    next
}

fn scan_group_openers<'t>(w: &Writer<'t>, texts: &[N<'t>], only: Bracket<'t>) -> Vec<Bracket<'t>> {
    let mut openers = Vec::new();
    let mut depth = 0;
    for &node in texts.iter().rev() {
        let bytes = text(node).as_bytes();
        let end = if id(node) == id(only.0) {
            only.1
        } else {
            bytes.len()
        };
        let mut escaped = w.escapes_of(node).iter().rev().peekable();
        for at in (0..end).rev() {
            while escaped.peek().is_some_and(|&&skip| skip > at) {
                escaped.next();
            }
            if escaped.peek().is_some_and(|&&skip| skip == at) {
                escaped.next();
                continue;
            }
            match bytes.get(at) {
                Some(b']') => depth += 1,
                Some(b'[') if depth > 0 => depth -= 1,
                Some(b'[') => openers.push((node, at)),
                _ => {}
            }
        }
    }
    openers
}

/// The other direction of a chain crosses only verbatim code and one-character text brackets.
fn forward_probe_openers<'t>(
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    only: Bracket<'t>,
) -> Vec<Bracket<'t>> {
    let Some(index) = expected.iter().position(|n| id(*n) == id(only.0)) else {
        return Vec::new();
    };
    if text(only.0) != "[" {
        return Vec::new();
    }
    let mut openers = Vec::new();
    for &node in expected.iter().skip(index + 1) {
        if ty(node) == "code" {
            continue;
        }
        if ty(node) != "text" || text(node) != "[" {
            break;
        }
        if !probe.escapes.get(&id(node)).is_some_and(|a| a.contains(&0)) {
            openers.push((node, 0));
        }
    }
    openers
}

#[allow(clippy::too_many_arguments)]
fn advance_probe_chain<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    chains: &mut ProbeChains<'t>,
    only: Bracket<'t>,
    remaining: usize,
) -> usize {
    if text(only.0).as_bytes().get(only.1) != Some(&b'[') {
        *chains = ProbeChains::default();
        return 0;
    }
    let backward = chains
        .backward
        .first()
        .is_some_and(|&b| same_bracket(b, only));
    let forward = chains
        .forward
        .first()
        .is_some_and(|&b| same_bracket(b, only));
    if backward || forward {
        let candidates = if backward {
            openers_before(probe, expected, only)
        } else {
            forward_probe_openers(probe, expected, only)
        };
        let skipped = batch_probe_brackets(
            w,
            c,
            probe,
            e,
            expected,
            flags,
            takes,
            &candidates,
            remaining,
        );
        if skipped > 0 {
            *chains = ProbeChains::default();
            return skipped;
        }
    }
    *chains = ProbeChains {
        backward: openers_before(probe, expected, only),
        forward: forward_probe_openers(probe, expected, only),
    };
    0
}

fn same_bracket(a: Bracket<'_>, b: Bracket<'_>) -> bool {
    id(a.0) == id(b.0) && a.1 == b.1
}

#[allow(clippy::too_many_arguments)]
fn batch_probe_brackets<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    candidates: &[Bracket<'t>],
    remaining: usize,
) -> usize {
    if remaining < 3 || !c.trials.is_empty() {
        return 0;
    }
    let mut size = (remaining - 1).min(candidates.len().saturating_sub(1));
    while size >= 2 {
        if batch_candidates_taken(takes, candidates, size)
            && let Some((mut trial, charged)) =
                trial_probe_batch(w, c, probe, expected, flags, candidates, size)
            && w.work_chars.saturating_add(charged) <= w.work_limit.min(w.work_cap)
            && candidates.get(size).is_some_and(|&target| {
                verify_probe_batch(&mut trial, e, expected, flags, takes, target)
            })
        {
            for &(node, at) in candidates.iter().take(size + 1) {
                escape_at(w, c, node, at);
                add_probe_escape(probe, node, at);
            }
            w.parses += size + 1;
            w.work_chars = w.work_chars.saturating_add(charged);
            return size + 1;
        }
        size >>= 1;
    }
    0
}

fn batch_candidates_taken(takes: &Takes<'_>, candidates: &[Bracket<'_>], size: usize) -> bool {
    candidates
        .iter()
        .take(size + 1)
        .all(|&(node, at)| takes.takes(node, at))
}

fn verify_probe_batch<'t>(
    trial: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    target: Bracket<'t>,
) -> bool {
    let mut kinds = ProbeKinds {
        blocks: None,
        partners: None,
    };
    let Some((asked, lossy, ousted, pure)) = probe_round(trial, e, expected, flags, &mut kinds)
    else {
        return false;
    };
    pure && !lossy
        && ousted.is_empty()
        && asked.len() == 1
        && asked
            .first()
            .is_some_and(|&escape| same_bracket(escape, target))
        && takes.takes(target.0, target.1)
}

fn trial_probe_batch<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    flags: u32,
    candidates: &[Bracket<'t>],
    size: usize,
) -> Option<(Writer<'t>, usize)> {
    let mut trial = isolated_probe_writer(w, probe);
    let unit = candidates
        .iter()
        .take(size)
        .all(|&(node, at)| text(node) == "[" && at == 0);
    let first = format!("{}\n", write_inlines(&mut trial, expected, flags));
    if unit {
        for &(node, at) in candidates.iter().take(size) {
            if !trial_escape(w, c, &mut trial.sp, node, at) {
                return None;
            }
        }
        let final_len = write_inlines(&mut trial, expected, flags).len() + 1;
        if final_len == first.len() + size {
            return Some((trial, (size + 1) * first.len() + size * (size + 1) / 2));
        }
        return None;
    }
    let mut charged = first.len();
    for &(node, at) in candidates.iter().take(size) {
        if !trial_escape(w, c, &mut trial.sp, node, at) {
            return None;
        }
        charged += write_inlines(&mut trial, expected, flags).len() + 1;
    }
    Some((trial, charged))
}

fn trial_escape<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    probe: &mut Spelling<'t>,
    node: N<'t>,
    at: usize,
) -> bool {
    if c.marks.get(&id(node)).and_then(|m| m.get(&at)) == Some(&false)
        || w.escapes_of(node).contains(&at)
        || probe
            .escapes
            .get(&id(node))
            .is_some_and(|a| a.contains(&at))
    {
        return false;
    }
    add_probe_escape(probe, node, at);
    true
}

fn add_probe_escape(probe: &mut Spelling<'_>, node: N<'_>, at: usize) {
    let list = probe.escapes.entry(id(node)).or_default();
    list.push(at);
    list.sort_unstable();
}

/// A batch trial gets the fixed options and no mutable readback stores of the real writer.
fn isolated_probe_writer<'t>(w: &Writer<'t>, probe: &Spelling<'t>) -> Writer<'t> {
    let mut trial = Writer::new(w.pool, w.align_tables);
    trial.matchers.clone_from(&w.matchers);
    trial.extensions.clone_from(&w.extensions);
    trial.sp = probe.clone();
    trial.forms.clone_from(&w.forms);
    trial.round_forms.clone_from(&w.round_forms);
    trial.glued.clone_from(&w.glued);
    trial.braced_anyway.clone_from(&w.braced_anyway);
    trial.facts.clone_from(&w.facts);
    trial.wrap_points.clone_from(&w.wrap_points);
    trial.wrap_starts.clone_from(&w.wrap_starts);
    trial.abbreviations.clone_from(&w.abbreviations);
    trial.link_keys = w.link_keys.clone();
    trial.core_sources.clone_from(&w.core_sources);
    trial.kind_escapes = w.kind_escapes;
    trial.closer_kinds = w.closer_kinds;
    trial.whole_trials = w.whole_trials;
    trial.no_mark_text = w.no_mark_text;
    trial.open_above.clone_from(&w.open_above);
    trial.raw_refs.clone_from(&w.raw_refs);
    trial.tree_refs = w.tree_refs;
    trial.tree_ref_ids.clone_from(&w.tree_ref_ids);
    trial.strict_pairs = w.strict_pairs;
    trial.stand_ins.clone_from(&w.stand_ins);
    trial.collapsed_reads.clone_from(&w.collapsed_reads);
    trial
        .collapsed_candidates
        .clone_from(&w.collapsed_candidates);
    trial
}

/// What one probe round asks for: its escapes, whether it found losses, and the escapes a brace ousts.
type ProbeRound<'t> = (Vec<(N<'t>, usize)>, bool, Vec<(N<'t>, usize)>, bool);

/// C2-I-118: counts, once per group, the inline constructs around the content of each inline node of `group`.
/// A probe writes that content apart, and read from the top it would nest past the cap the document reads it at:
/// every deeper level then differs, and the probes of those levels repeat the whole content once per level.
pub fn count_open_above<'t>(w: &mut Writer<'t>, group: Arr<'t>) {
    let key = group.first().map(|n| (id(n), group.len()));
    if key.is_none() || w.open_above_of == key {
        return;
    }
    w.open_above_of = key;
    w.open_above.clear();
    let mut pending: Vec<(N<'t>, Option<usize>)> = group.iter().map(|n| (n, None)).collect();
    while let Some((n, above)) = pending.pop() {
        let own = above.or_else(|| super::node::is_inline_parent(n).then_some(0));
        if let Some(open) = own.filter(|&open| open > 0) {
            w.open_above.insert(id(n), open);
        }
        super::node::for_each_slot(n, false, &mut |kids, _, _| {
            pending.extend(kids.iter().map(|k| (k, own.map(|open| open + 1))));
        });
    }
}

/// One round of a probe, in the spelling of the probe: the escapes it asked for, whether it found losses,
/// and the escapes a brace of case one may take out.
fn probe_round<'t>(
    w: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    kinds: &mut ProbeKinds<'t>,
) -> Option<ProbeRound<'t>> {
    // A probe respells in its own spelling, which the journal of the round does not cover.
    let journal = w.attempts_journal.take();
    let result = probe_round_in(w, e, expected, flags, kinds);
    w.attempts_journal = journal;
    result
}

fn probe_round_in<'t>(
    w: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    kinds: &mut ProbeKinds<'t>,
) -> Option<ProbeRound<'t>> {
    let open_above = w.open_above.get(&id(e)).copied().unwrap_or(0);
    let chunk = Chunk::nested(
        format!("{}\n", write_inlines(w, expected, flags)),
        open_above,
    );
    let parsed = chunk.parse(w);
    let source = chunk.text().to_string();
    let block = children(parsed).single()?;
    if ty(block) != "paragraph" {
        return None;
    }
    let mut probe = Check {
        flags,
        source: Some(source),
        identity_v1: w.identity_v1.then_some(()),
        ..Check::default()
    };
    compare_inlines(w, &mut probe, expected, children(block), e);
    if w.kind_escapes {
        escape_probe_kinds(w, &mut probe, expected, &mut kinds.blocks);
        // Every bracketed node writes a `]`: without one there is no partner to escape.
        if chunk.text().contains(']') {
            let partners = kinds
                .partners
                .get_or_insert_with(|| partner_closers(expected));
            escape_partner_closers(w, &mut probe, partners);
        }
    }
    extend_chains(w, &mut probe);
    let pure = probe.escapes.len() == 1
        && probe.constructs.len() == 1
        && probe.forms.is_empty()
        && probe.retracted.is_empty()
        && probe.trials.is_empty()
        && probe.losses.is_empty()
        && !probe.misaligned;
    Some((probe.escapes, !probe.losses.is_empty(), probe.ousted, pure))
}

/// C2-W-088: a probe round escapes every opener of each kind its parse reports
/// in the probed inlines, read as one leaf block, as a round of the group does.
/// A C2-W-125 trial or closer repair gives no kind (CC-1568).
fn escape_probe_kinds<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    expected: &[N<'t>],
    blocks: &mut Option<KindBlocks<'t>>,
) {
    let reported: Vec<(N<'t>, usize)> = c
        .escapes
        .iter()
        .filter(|&&(n, at)| {
            !c.closers.contains(&(id(n), at))
                && !c.own_escapes.contains(&(id(n), at))
                && !c.trials.iter().any(|&(t, a)| a == at && id(t) == id(n))
        })
        .copied()
        .collect();
    if reported.is_empty() {
        return;
    }
    let blocks = blocks.get_or_insert_with(|| KindBlocks::content(expected));
    let mut done = HashSet::new();
    for (n, at) in reported {
        let line = c.line_escapes.contains(&(id(n), at));
        let Some(key) = blocks.key(n, at, line) else {
            continue;
        };
        if done.insert(key.clone()) {
            for (m, offset) in blocks.openers(0, &key) {
                escape_at(w, c, m, offset);
            }
        }
    }
}

/// Each `]` of a bracketed content with the `[` of that content it closes.
pub type Partners<'t> = Vec<((N<'t>, usize), (N<'t>, usize))>;

/// The bracket partners in the content of each bracketed node below `nodes`.
pub fn partner_closers<'t>(nodes: &[N<'t>]) -> Partners<'t> {
    let mut partners = Vec::new();
    let mut pending: Vec<N<'t>> = nodes.to_vec();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            continue;
        }
        if closing_mark(ty(node)) != Some(b']') {
            let (title, caption) = outer_text(node);
            pending.extend(title.into_iter().flatten());
            pending.extend(caption);
            pending.extend(children(node).iter());
            continue;
        }
        let mut open: Vec<(N<'t>, usize)> = Vec::new();
        let mut content: Vec<N<'t>> = children(node).iter().collect();
        content.reverse();
        while let Some(n) = content.pop() {
            if closing_mark(ty(n)) == Some(b']') {
                pending.push(n);
            } else if ty(n) == "text" {
                for (at, &b) in text(n).as_bytes().iter().enumerate() {
                    match b {
                        b'[' => open.push((n, at)),
                        b']' => {
                            if let Some(partner) = open.pop() {
                                partners.push(((n, at), partner));
                            }
                        }
                        _ => {}
                    }
                }
            } else if has(n, "children") {
                content.extend(children(n).iter().rev());
            }
        }
    }
    partners
}

/// C2-W-125 case five: a `[` escaped in the content of a bracketed node leaves
/// the `]` it paired with bare, which would end that node early; that `]` takes
/// its backslash in the same round.
pub fn escape_partner_closers<'t>(w: &Writer<'t>, c: &mut Check<'t>, partners: &Partners<'t>) {
    for &((n, at), (p, pat)) in partners {
        if is_escaped(w, c, p, pat) {
            escape_at(w, c, n, at);
        }
    }
}

fn escape_content_construct<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    let kids = children(e);
    if !has(e, "children") || kids.is_empty() {
        return false;
    }
    let word = w.stand_in(e, "word", "x");
    let mut flat: Vec<N<'t>> = Vec::with_capacity(kids.len() + 1);
    flat.push(word);
    for n in kids {
        flat.push(if ty(n) == "soft_break" {
            w.stand_in(n, "space", " ")
        } else {
            n
        });
    }
    let mut with_word = vec![word];
    with_word.extend(kids.iter());
    let variants: Vec<Vec<N<'t>>> = if is_break(kids.first()) {
        vec![with_word, flat]
    } else {
        vec![refs(kids), with_word, flat]
    };
    let flags = content_flags(c, e);
    for expected in variants {
        if let Some(found) = probe_escapes(w, c, e, &expected, flags, Site::Content, &Takes::All) {
            return found;
        }
    }
    false
}

const MAX_ACROSS: usize = 16;

fn is_paired_mark(n: V<'_>) -> bool {
    matches!(
        ty(n),
        "emphasis"
            | "strong"
            | "underline"
            | "strike"
            | "highlight"
            | "superscript"
            | "subscript"
            | "insert"
            | "delete"
            | "link"
    ) && has(n, "children")
}

/// The terminal link of a nested chain has no markup that can expose another label opener.
fn settled_terminal(link: V<'_>) -> bool {
    let kids = children(link);
    kids.iter().any(|k| ty(k) == "link")
        || (kids.len() == 1 && kids.first().is_some_and(|k| ty(k) == "text"))
}

/// Whether bare text holds another construct opener or an unclosed bracket.
fn text_can_cross(w: &Writer<'_>, node: V<'_>, flags: u32, brackets: &mut usize) -> bool {
    let escaped = escape_offsets(w, node, flags);
    let mut next = 0;
    for (at, &b) in text(node).as_bytes().iter().enumerate() {
        if escaped.get(next) == Some(&at) {
            next += 1;
            continue;
        }
        match b {
            b'`' | b'<' | b'{' | b'$' | b':' => return true,
            b'[' => *brackets += 1,
            b']' if *brackets > 0 => *brackets -= 1,
            _ => {}
        }
    }
    false
}

/// A link bounds its own bracket pairs only if every nested label is settled as well.
fn can_cross_link_closer(w: &Writer<'_>, kids: Arr<'_>, flags: u32) -> bool {
    let mut brackets = 0;
    let mut pending: Vec<(V<'_>, u32)> = kids.iter().rev().map(|n| (n, flags)).collect();
    while let Some((node, flags)) = pending.pop() {
        match ty(node) {
            "link" => {
                if !settled_terminal(node)
                    || can_cross_link_closer(w, children(node), flags | IN_BRACKET)
                {
                    return true;
                }
            }
            "text" => {
                if text_can_cross(w, node, flags, &mut brackets) {
                    return true;
                }
            }
            "strong" | "emphasis" => {
                let inside = flags
                    | if ty(node) == "strong" {
                        IN_STRONG
                    } else {
                        IN_EMPHASIS
                    };
                pending.extend(children(node).iter().rev().map(|n| (n, inside)));
            }
            _ => return true,
        }
    }
    brackets != 0
}

fn opens_across(value: &str) -> bool {
    value.contains(['[', '`', '<', '{', '$', ':'])
}

fn escape_across_closer<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize) -> bool {
    let Some(&e) = es.get(i) else { return false };
    // A span and a note close with a bracket as a link does (C2-W-088).
    let bracketed = matches!(ty(e), "span" | "inline_footnote") && has(e, "children");
    if !(is_paired_mark(e) || bracketed)
        || !written_texts_below(e).iter().any(|t| opens_across(text(t)))
    {
        return false;
    }
    let note = ty(e) == "inline_footnote";
    let flags = content_flags(c, e) | if note { IN_NOTE } else { 0 };
    let link = ty(e) == "link";
    if link && !can_cross_link_closer(w, children(e), flags) {
        return false;
    }
    let outer = c.flags;
    let spelled = write_inlines(w, &[e], outer);
    let content = write_inlines(w, &refs(children(e)), flags);
    let tail = match ty(e) {
        "link" | "span" => spelled.len().saturating_sub(1 + content.len()),
        "inline_footnote" => spelled.len().saturating_sub(2 + content.len()),
        _ => (spelled.len().saturating_sub(content.len())) / 2,
    };
    let closer_text = spelled
        .get(spelled.len().saturating_sub(tail)..)
        .unwrap_or("")
        .to_string();
    let closer = w.stand_in(e, "closer", &closer_text);
    let word = w.stand_in(e, "word", "x");
    let end = es.len().min(i + 1 + MAX_ACROSS);
    let mut inlines: Vec<N<'t>> = refs(children(e));
    inlines.push(closer);
    inlines.extend(es.get(i + 1..end).unwrap_or(&[]).iter().copied());
    let takes = Takes::Across {
        closer: id(closer),
        word: id(word),
        own: written_texts_below(e).into_iter().map(id).collect(),
        mark: closing_mark(ty(e)),
        note,
    };
    if probe_escapes(w, c, e, &inlines, flags, Site::Across, &takes) == Some(true) {
        return true;
    }
    let mut behind = vec![word];
    behind.extend(inlines);
    probe_escapes(w, c, e, &behind, flags, Site::Across, &takes) == Some(true)
}

fn escape_content_line<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if !has(e, "children") {
        return false;
    }
    let nodes = refs(children(e));
    for (at, &node) in nodes.iter().enumerate() {
        if has(node, "children") && escape_content_line(w, c, node) {
            return true;
        }
        let Some(&next) = nodes.get(at + 1) else {
            continue;
        };
        if !is_break(Some(node))
            || ty(next) != "text"
            || !has_opener_shape(&nodes, at + 1)
            || !opens_block_alone(w, c, &nodes, at + 1)
        {
            continue;
        }
        if escape_run_opener(w, c, &nodes, at + 1) {
            return true;
        }
    }
    false
}

fn opens_block_alone<'t>(w: &mut Writer<'t>, c: &Check<'t>, nodes: &[N<'t>], from: usize) -> bool {
    let mut end = from;
    while nodes.get(end).is_some_and(|n| !is_break(Some(*n))) {
        end += 1;
    }
    let line = write_inlines(w, nodes.get(from..end).unwrap_or(&[]), c.flags);
    if let Some(&known) = w.line_opens.get(&line) {
        return known;
    }
    if exhausted(w) {
        return false;
    }
    let chunk = Chunk::new(line.clone());
    let opens = children(chunk.parse(w))
        .single()
        .is_none_or(|p| ty(p) != "paragraph");
    w.line_opens.insert(line, opens);
    opens
}

fn opener_shift(a: V<'_>) -> usize {
    match ty(a) {
        "image" | "literal_inline" | "inline_footnote" => 1,
        "math" => {
            if super::node::flag(a, "display") {
                2
            } else {
                1
            }
        }
        "smart_punctuation" => {
            let source = s(a, "source").unwrap_or("");
            if source.starts_with("{-") {
                2
            } else {
                usize::from(source.starts_with('-'))
            }
        }
        _ => 0,
    }
}

/// The first byte of the opener of `a`, where it is known.
fn opener_byte(a: V<'_>) -> Option<u8> {
    match ty(a) {
        "image" => Some(b'!'),
        "math" => Some(b'$'),
        "smart_punctuation" => s(a, "source").and_then(|x| x.bytes().next()),
        _ => None,
    }
}

fn is_chain_opener(a: V<'_>) -> bool {
    match ty(a) {
        "footnote_ref" => true,
        // Escaping a reference opener changes its label, so another bracket
        // in the same run need not open that reference (carve#6681).
        "link" | "image" | "span" | "inline_footnote" => !has(a, "key"),
        _ => false,
    }
}

fn holds_closer(node: V<'_>) -> bool {
    if ty(node) == "image" && s(node, "alt").is_some_and(|a| a.contains(']')) {
        return true;
    }
    children(node).iter().any(|c| {
        if ty(c) == "text" {
            text(c).contains(']')
        } else {
            holds_closer(c)
        }
    })
}

const SPAN_TYPES: &[&str] = &["code", "literal_inline", "math"];

/// The text node and offset `at` bytes into the run of text nodes starting at `es[i]`.
fn run_offset<'t>(es: &[N<'t>], i: usize, mut at: usize) -> Option<(N<'t>, usize)> {
    let mut k = i;
    while let Some(n) = text_at(es, k) {
        let len = text(n).len();
        if at < len {
            return Some((n, at));
        }
        at -= len;
        k += 1;
    }
    None
}

/// C2-W-090, C2-W-099: a dash takes the escape of the bare hyphen run it
/// stands in; `None` when that escape is already asked.
fn dash_run_start(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: N<'_>,
    start: usize,
    a: V<'_>,
) -> Option<usize> {
    if ty(a) != "smart_punctuation" || !s(a, "source").is_some_and(|x| x.starts_with('-')) {
        return Some(start);
    }
    let b = text(e).as_bytes();
    let mut start = start;
    while start > 0 && b.get(start - 1) == Some(&b'-') && !is_escaped(w, c, e, start - 1) {
        start -= 1;
    }
    (!is_escaped(w, c, e, start + 1)).then_some(start)
}

fn escape_opener<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    i: usize,
    at: usize,
    a: V<'_>,
) {
    let b = text(e).as_bytes();
    let mut start = at;
    while matches!(b.get(start), Some(b' ' | b'\t')) {
        start += 1;
    }
    if ty(a) == "inline_footnote" && escape_early_note_closer(w, c, es, i, start) {
        return;
    }
    let Some(start) = dash_run_start(w, c, e, start, a) else {
        return;
    };
    let shifted = start + opener_shift(a);
    // The opener's second character can sit in the next text node (C2-W-099).
    if shifted >= b.len()
        && b.get(start).copied() == opener_byte(a)
        && run_offset(es, i, shifted).is_some_and(|(n, k)| escape_at(w, c, n, k))
    {
        return;
    }
    if escape_at(w, c, e, shifted) {
        let opener = b.get(shifted).copied();
        if (opener == Some(b'[') && is_chain_opener(a))
            || (opener == Some(b'`') && SPAN_TYPES.contains(&ty(a)))
        {
            c.chains.push((
                e,
                shifted,
                Built {
                    kind: ty(a).to_string(),
                    start: span(a).map(|p| p.0),
                    holds_closer: holds_closer(a),
                },
            ));
        }
    } else if !escape_at(w, c, e, start) {
        lose_value(c, e, start);
    }
}

/// C2-W-125 case eight: a text `^[` whose span keeps a caret pair of the tree ordinary (C2-I-089) stays
/// bare, and the bare `]` that closed it early takes the backslash. Each round reaches the next such `]`.
fn escape_early_note_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    start: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    let b = text(e).as_bytes();
    // The `[` of the opener can start the next text node of a supplied tree.
    let split = start + 1 == b.len();
    let bracket = if split {
        es.get(i + 1)
            .filter(|n| ty(**n) == "text")
            .and_then(|n| text(*n).as_bytes().first().copied())
    } else {
        b.get(start + 1).copied()
    };
    let later = es.get(i + 1..).unwrap_or(&[]);
    if b.get(start) != Some(&b'^')
        || bracket != Some(b'[')
        || !later.iter().any(|n| holds_caret_pair(*n))
    {
        return false;
    }
    if c.notes_done.contains(&(id(e), start)) {
        return true;
    }
    let closer = if split {
        early_note_closer(w, c, es, i + 1, 1)
    } else {
        early_note_closer(w, c, es, i, start + 2)
    };
    if !closer.is_some_and(|(n, at)| escape_closer_of(w, c, n, at)) {
        return false;
    }
    c.early_closers += 1;
    later_note_closers(w, c, es, i, start + 2);
    true
}

fn escape_closer_of<'t>(w: &Writer<'t>, c: &mut Check<'t>, n: N<'t>, at: usize) -> bool {
    if !escape_at(w, c, n, at) {
        return false;
    }
    c.closers.insert((id(n), at));
    true
}

/// C2-W-088: the round escapes for every note its parse reports, also those the comparison does not reach
/// behind a node that did not form, so each later text `^[` before a caret pair takes its early closer.
fn later_note_closers<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize, from: usize) {
    for (k, &t) in es.iter().enumerate().skip(i) {
        let behind = es.get(k + 1..).unwrap_or(&[]);
        if ty(t) != "text" || !behind.iter().any(|n| holds_caret_pair(*n)) {
            continue;
        }
        let b = text(t).as_bytes();
        let mut at = if k == i { from } else { 0 };
        while at + 1 < b.len() {
            if b.get(at..at + 2) != Some(b"^[") {
                at += 1;
                continue;
            }
            if !is_escaped(w, c, t, at)
                && !is_escaped(w, c, t, at + 1)
                && early_note_closer(w, c, es, k, at + 2)
                    .is_some_and(|(n, p)| escape_closer_of(w, c, n, p))
            {
                c.notes_done.insert((id(t), at));
            }
            at += 2;
        }
    }
}

/// The bare `]` of the text from `es[i]` at `from` on that no bare `[` there pairs with. A node of the
/// tree between, as a strong, a code span or a link, holds no bracket of the note.
fn early_note_closer<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    i: usize,
    from: usize,
) -> Option<(N<'t>, usize)> {
    let mut depth = 0usize;
    for (k, &t) in es.iter().enumerate().skip(i) {
        if ty(t) != "text" {
            continue;
        }
        let b = text(t).as_bytes();
        let start = if k == i { from } else { 0 };
        for (at, &ch) in b.iter().enumerate().skip(start) {
            if !matches!(ch, b'[' | b']') || is_escaped(w, c, t, at) {
                continue;
            }
            if ch == b'[' {
                depth += 1;
            } else if depth == 0 {
                return Some((t, at));
            } else {
                depth -= 1;
            }
        }
    }
    None
}

/// Whether the parse holds a construct the tree does not hold. In a group with a caret pair, case eight can keep a
/// text `^[` bare, so there only a construct on another text `[` counts.
pub fn reports_construct(c: &Check<'_>, group: Arr<'_>) -> bool {
    if c.constructs.is_empty() {
        return false;
    }
    if !group.iter().any(holds_caret_pair) {
        return true;
    }
    c.constructs.iter().any(|&(n, at)| {
        let b = text(n).as_bytes();
        b.get(at) == Some(&b'[') && (at == 0 || b.get(at - 1) != Some(&b'^'))
    })
}

/// Whether `node` or a node below it is link or span text starting with a caret, whose bracket forms
/// `[^`. One inside an inline footnote opens nothing there (C2-I-089).
fn holds_caret_pair(node: V<'_>) -> bool {
    let leading = matches!(ty(node), "link" | "span")
        && children(node)
            .first()
            .is_some_and(|f| ty(f) == "text" && text(f).starts_with('^'));
    leading || (ty(node) != "inline_footnote" && children(node).iter().any(holds_caret_pair))
}

/// C2-W-125 case eight: the trials of a round that escaped an early note closer read the note it undoes.
pub fn drop_early_trials(c: &mut Check<'_>) {
    if c.early_closers == 0 {
        return;
    }
    for (n, at) in std::mem::take(&mut c.trials) {
        c.drop_escape(id(n), at);
        if let Some(m) = c.marks.get_mut(&id(n)) {
            m.remove(&at);
        }
    }
}

fn sigil_of(b: &[u8], at: usize) -> u8 {
    match at.checked_sub(1).and_then(|p| b.get(p)) {
        Some(&x @ (b'!' | b'^')) => x,
        _ => 0,
    }
}

fn bracket_run(b: &[u8], at: usize) -> (usize, usize) {
    let in_run = |k: usize| {
        b.get(k) == Some(&b'[')
            || (matches!(b.get(k), Some(b'!' | b'^')) && b.get(k + 1) == Some(&b'['))
    };
    let mut start = at;
    while start > 0 && in_run(start - 1) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < b.len() && in_run(end) {
        end += 1;
    }
    (start, end)
}

fn escape_footnote_brackets<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: usize,
    end: usize,
) {
    let b = text(node).as_bytes();
    for k in at + 1..end {
        if b.get(k) != Some(&b'[') {
            continue;
        }
        if b.get(k + 1) != Some(&b'^') || k + 2 >= end {
            return;
        }
        escape_at(w, c, node, k);
    }
}

fn escape_brackets<'t>(w: &Writer<'t>, c: &mut Check<'t>, node: N<'t>, at: usize, a: &Built) {
    let b = text(node).as_bytes();
    let (start, end) = bracket_run(b, at);
    if !b.get(end..).is_some_and(|r| r.contains(&b']')) {
        return;
    }
    if a.kind == "footnote_ref" {
        escape_footnote_brackets(w, c, node, at, end);
        return;
    }
    // A closer inside the construct can take the next bracket after this one
    // is escaped; the next parse must decide whether it reports that opener.
    if a.holds_closer {
        return;
    }
    let sigil = sigil_of(b, at);
    let opens =
        |k: usize| sigil_of(b, k) == sigil && (sigil == b'^' || b.get(k + 1) != Some(&b'^'));
    let mut k = at;
    while k > start {
        k -= 1;
        if b.get(k) != Some(&b'[') {
            continue;
        }
        if !opens(k) {
            break;
        }
        escape_at(w, c, node, k);
    }
    for k in at + 1..end {
        if b.get(k) != Some(&b'[') {
            continue;
        }
        if !opens(k) {
            return;
        }
        escape_at(w, c, node, k);
    }
}

fn escape_following_runs<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    from: usize,
    width: usize,
) {
    let b = text(node).as_bytes();
    let mut starts = Vec::new();
    let mut start = b
        .get(from..)
        .and_then(|r| r.iter().position(|&x| x == b'`'))
        .map(|p| p + from);
    while let Some(st) = start {
        let mut end = st + 1;
        while b.get(end) == Some(&b'`') {
            end += 1;
        }
        if end - st != width {
            return;
        }
        starts.push(st);
        start = b
            .get(end..)
            .and_then(|r| r.iter().position(|&x| x == b'`'))
            .map(|p| p + end);
    }
    for &st in starts.iter().take(starts.len().saturating_sub(1)) {
        escape_at(w, c, node, st);
    }
}

fn last_bare_backtick(source: &str) -> Option<usize> {
    let mut slashes = 0;
    let mut last = None;
    for (at, &b) in source.as_bytes().iter().enumerate() {
        if b == b'`' && slashes % 2 == 0 {
            last = Some(at);
        }
        slashes = if b == b'\\' { slashes + 1 } else { 0 };
    }
    last
}

fn escape_backticks<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: usize,
    a: &Built,
    last_bare: Option<usize>,
) {
    let b = text(node).as_bytes();
    let mut run = at;
    while b.get(run) == Some(&b'`') {
        run += 1;
    }
    let Some(source) = c.source.clone() else {
        return;
    };
    let Some(pos) = a.start else {
        escape_following_runs(w, c, node, run, run - at);
        return;
    };
    let src = source.as_bytes();
    let Some(mut start) = src
        .get(pos.min(src.len())..)
        .and_then(|r| r.iter().position(|&x| x == b'`'))
        .map(|p| p + pos)
    else {
        return;
    };
    let end = start + run - at;
    while start < end && src.get(start) == Some(&b'`') {
        start += 1;
    }
    if start != end || src.get(end) == Some(&b'`') {
        return;
    }
    if last_bare.is_some_and(|l| l >= end) {
        return;
    }
    for k in at + 1..run {
        escape_at(w, c, node, k);
    }
}

/// Extends the escapes of the chains that this round places by those the procedure would place behind each.
pub fn extend_chains<'t>(w: &Writer<'t>, c: &mut Check<'t>) {
    if c.chains.is_empty() {
        return;
    }
    let placed: AddrSet<(usize, usize)> = c.escapes.iter().map(|(n, at)| (id(n), *at)).collect();
    let last_bare = c.source.as_deref().and_then(last_bare_backtick);
    let chains = std::mem::take(&mut c.chains);
    for (node, at, a) in &chains {
        if !placed.contains(&(id(node), *at)) {
            continue;
        }
        if text(node).as_bytes().get(*at) == Some(&b'`') {
            escape_backticks(w, c, *node, *at, a, last_bare);
        } else {
            escape_brackets(w, c, *node, *at, a);
        }
    }
    c.chains = chains;
}

#[derive(Default)]
struct Cursor {
    i: usize,
    vi: usize,
    j: usize,
    aj: usize,
    anchor: Option<usize>,
    anchor_byte: usize,
    expected_lines: LineCount,
    actual_lines: LineCount,
}

/// The line endings spelled before child `upto` of a run, counted forward so a paragraph is walked once.
#[derive(Default)]
struct LineCount {
    upto: usize,
    lines: usize,
}

impl LineCount {
    fn before<'v>(&mut self, at: usize, node: impl Fn(usize) -> Option<V<'v>>) -> usize {
        if at < self.upto {
            *self = Self::default();
        }
        while self.upto < at {
            self.lines += node(self.upto).map_or(0, super::node::newlines);
            self.upto += 1;
        }
        self.lines
    }
}

/// C2-A-175: ruby pair text takes the escapes of a bracket, not those of a paired mark.
fn mark_content(node: V<'_>, m: u8) -> Vec<V<'_>> {
    if m == b'[' || m == b']' {
        written_inlines(node)
    } else {
        refs(children(node))
    }
}

fn escape_mark<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    start: usize,
    from: usize,
    m: u8,
) -> bool {
    for (at, &node) in nodes.iter().enumerate().skip(start) {
        if ty(node) != "text" {
            if escape_mark(w, c, &mark_content(node, m), 0, 0, m) {
                return true;
            }
            continue;
        }
        let b = text(node).as_bytes();
        let begin = if at == start { from } else { 0 };
        for (k, &x) in b.iter().enumerate().skip(begin) {
            if x == m && escape_at(w, c, node, k) {
                return true;
            }
        }
    }
    false
}

/// `escape_mark` for the closing mark of a node that ended early; the escape is kept in `c.closers`.
fn escape_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    start: usize,
    from: usize,
    m: u8,
) -> bool {
    if !escape_mark(w, c, nodes, start, from, m) {
        return false;
    }
    if let Some(&(n, at)) = c.escapes.last() {
        c.closers.insert((id(n), at));
    }
    true
}

fn closed_early<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    vi: usize,
    owner: N<'t>,
) {
    let m = closing_mark(ty(owner));
    if matches!(ty(owner), "emphasis" | "strong") && has_other_form(w, c, owner) {
        change_form(c, owner);
    } else if m.is_some_and(|m| escape_closer(w, c, es, i, vi, m)) {
        c.cut = true;
    } else {
        // The wrapper has already read back. If a prior child changed and a
        // later construct is missing, name that construct rather than the
        // wrapper that still surrounds it (C2-W-124).
        let lost_child = es
            .get(i)
            .copied()
            .filter(|n| ty(*n) != "text" && !c.losses.is_empty());
        c.losses.push((lost_child.unwrap_or(owner), None));
    }
}

fn is_brace_line(node: Option<V<'_>>) -> bool {
    node.is_some_and(|n| ty(n) == "text" && text(n).starts_with('{') && text(n).ends_with('}'))
}

fn opener_line(es: &[N<'_>], from: usize) -> usize {
    let mut at = from;
    while at + 2 < es.len()
        && is_brace_line(es.get(at).copied())
        && is_break(es.get(at + 1).copied())
    {
        at += 2;
    }
    at
}

fn ended_early<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], i: usize, owner: N<'t>) {
    let line = if is_break(es.get(i).copied()) {
        es.get(i + 1).copied()
    } else {
        None
    };
    if let Some(l) = line.filter(|l| ty(l) == "text" && ends_line_with_cr(text(l), 0)) {
        lose_value(c, l, past_blanks(text(l), 0));
        return;
    }
    let prev = i.checked_sub(1).and_then(|p| es.get(p)).copied();
    if i > 0 && !is_break(es.get(i).copied()) && escape_end(w, c, last_text(prev), false) {
        return;
    }
    if i > 0 && is_break(prev) {
        escape_line_start(w, c, es, opener_line(es, i), owner);
    } else if closing_mark(ty(owner)).is_some() {
        closed_early(w, c, es, i, 0, owner);
    } else if is_break(es.get(i).copied()) && i + 1 < es.len() {
        escape_line_start(w, c, es, opener_line(es, i + 1), owner);
    } else {
        c.losses.push((es.get(i).copied().unwrap_or(owner), None));
    }
}

fn match_characters<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
    at: &mut Cursor,
    es: &[N<'t>],
    owner: N<'t>,
) -> bool {
    let value = text(e).as_bytes();
    let other = text(a).as_bytes();
    let length = value
        .len()
        .saturating_sub(at.vi)
        .min(other.len().saturating_sub(at.aj));
    for k in 0..length {
        if value.get(at.vi + k) == other.get(at.aj + k) {
            continue;
        }
        // C2-W-125: behind a content that ended early the parse holds the rest of that content as text, which opens nothing.
        if c.cut {
            return false;
        }
        // C2-W-124, C2-W-091: the parse drops the blanks that start a line. They are the loss of the text, and the
        // comparison goes on behind them, so that a construct there is reported in the same round.
        if is_blank(value.get(at.vi + k)) && at_line_start(e, es, at.i, at.vi + k, owner) {
            lose_value(c, e, at.vi + k);
            at.vi += k;
            at.aj += k;
            while is_blank(value.get(at.vi)) {
                at.vi += 1;
            }
            return match_characters(w, c, e, a, at, es, owner);
        }
        if !escape_at(w, c, e, at.vi + k) {
            lose_value(c, e, at.vi + k);
        } else if at.vi + k == 0
            && at.i.checked_sub(1).and_then(|i| es.get(i)).is_some_and(|prior|
                closing_mark(ty(*prior)) == value.first().copied())
        {
            c.behind.insert((id(e), 0));
        }
        return false;
    }
    at.vi += length;
    at.aj += length;
    if at.aj == other.len() {
        at.j += 1;
        at.aj = 0;
    }
    true
}

fn is_blank(b: Option<&u8>) -> bool {
    matches!(b, Some(b' ' | b'\t'))
}

/// Whether the offset `at` of `e`, the node `es[i]` of `owner`, starts a line of the written content.
fn at_line_start(e: V<'_>, es: &[N<'_>], i: usize, at: usize, owner: V<'_>) -> bool {
    if at > 0 {
        return text(e).as_bytes().get(at - 1) == Some(&b'\n');
    }
    if i > 0 {
        return is_break(es.get(i - 1).copied());
    }
    ty(owner) == "paragraph"
}

/// Where the construct `a` starts in `e`: past the blanks that start a line, which the parse drops (a lost value,
/// C2-W-124), except for a comment, whose source holds them (C2-I-023).
fn construct_start(e: V<'_>, es: &[N<'_>], at: &Cursor, a: V<'_>, owner: V<'_>) -> usize {
    let b = text(e).as_bytes();
    if ty(a) == "comment" || !at_line_start(e, es, at.i, at.vi, owner) {
        return at.vi;
    }
    let mut start = at.vi;
    while is_blank(b.get(start)) {
        start += 1;
    }
    start
}

fn starts_with_closer(node: V<'_>, next: Option<V<'_>>) -> bool {
    closing_mark(ty(node)).is_some_and(|m| {
        next.is_some_and(|n| ty(n) == "text" && text(n).as_bytes().first() == Some(&m))
    })
}

fn parse_ends_in_text<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: &Cursor,
    owner: N<'t>,
) -> bool {
    // C2-W-125: the node before read on into this text; once its repair closes it in place, the text reads as written.
    if c.cut {
        return false;
    }
    let cur = es.get(at.i).copied();
    if let Some(t) = cur.filter(|t| ty(t) == "text" && ends_line_with_cr(text(t), at.vi)) {
        lose_value(c, t, past_blanks(text(t), at.vi));
        return false;
    }
    let prev = at.i.checked_sub(1).and_then(|p| es.get(p)).copied();
    if at.vi == 0
        && let (Some(p), Some(t)) = (prev, cur)
    {
        if starts_with_closer(p, Some(t)) && repairs_inside(c, p) {
            // The node read on into this text; its own repair ends it.
            return false;
        }
        if starts_with_closer(p, Some(t)) && escape_at(w, c, t, 0) {
            c.behind.insert((id(t), 0));
            return false;
        }
    }
    if at.vi == 0 && at.i > 0 && is_break(prev) {
        escape_line_start(w, c, es, opener_line(es, at.i), owner);
    } else if closing_mark(ty(owner)).is_some() {
        closed_early(w, c, es, at.i, at.vi, owner);
    } else {
        c.losses.push((owner, None));
    }
    false
}

/// Whether this round escapes in the content of `node`: a bracket of C2-W-125, or the opener of a
/// construct the parse holds there, which already keeps `node` from reading on (C2-W-088).
fn repairs_inside(c: &Check<'_>, node: V<'_>) -> bool {
    texts_below(node).into_iter().any(|t| c.escapes_in(id(t)))
}

fn after_text_node<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    at.i += 1;
    at.vi = 0;
    if at.aj == 0 || es.get(at.i).is_some_and(|n| ty(n) == "text") {
        return true;
    }
    if es.get(at.i).is_none() {
        if !escape_reading_brace(w, c, owner)
            && !escape_in_content(w, c, owner)
            && !escape_end(w, c, last_text(Some(owner)), true)
        {
            c.losses.push((owner, None));
        }
    } else if at.j + 1 >= as_.len()
        && matches!(ty(owner), "emphasis" | "strong")
        && !joins_next(es, at.i)
        && !es.get(at.i).is_some_and(|&n| {
            reads_as_text(w, c, n) || holds_spelling(w, c, n, as_.get(at.j), at.aj)
        })
    {
        closed_early(w, c, es, at.i, 0, owner);
    } else {
        if es.get(at.i).is_some_and(|&n| w.is_lost(n)) {
            return step_over(w, c, es, as_, at);
        }
        let losses = c.losses.len();
        if respell(w, c, es, at.i) {
            return step_over(w, c, es, as_, at);
        }
        return c.losses.len() > losses && step_over(w, c, es, as_, at);
    }
    false
}

/// C2-W-125 case one, tried before the closer of case five: the last bare `{` of the content of
/// `owner` glued before a mark opens a braced construct that reads on past the end of `owner`.
fn escape_reading_brace<'t>(w: &Writer<'t>, c: &mut Check<'t>, owner: N<'t>) -> bool {
    let Some(t) = last_text(Some(owner)) else {
        return false;
    };
    let b = text(t).as_bytes();
    let brace = b.iter().rposition(|&x| x == b'{');
    let Some(at) = brace.filter(|&at| b.get(at + 1).is_some_and(|m| b"*/_~=^,+-".contains(m)))
    else {
        return false;
    };
    if !escape_at(w, c, t, at) {
        return false;
    }
    // A backslash of C2-W-125 gives no kind, and the parse behind the read-on content is not compared.
    c.closers.insert((id(t), at));
    c.cut = true;
    true
}

/// C2-W-125 case one, C2-W-088: the brace ending the content of `owner` reads with its closing mark as a braced
/// opener, so `owner` reads on. That repairs the tree's own node and gives no kind.
fn reads_into_closer(owner: V<'_>, n: V<'_>, at: usize) -> bool {
    text(n).as_bytes().get(at) == Some(&b'{')
        && at + 1 == text(n).len()
        && last_text(Some(owner)).is_some_and(|t| id(t) == id(n))
        && closing_mark(ty(owner)).is_some_and(|m| m != b']')
}

/// A note or extension that a lone bracket of its content keeps from forming reads as text.
fn reads_as_text(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> bool {
    matches!(ty(node), "span" | "inline_footnote" | "inline_extension")
        && has_lone_bracket(w, c, node)
}

/// Whether the text `a` holds the spelling of `e` from `offset` on: `e` did not form, and the content around it did
/// not end there.
fn holds_spelling<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    a: Option<V<'_>>,
    offset: usize,
) -> bool {
    let Some(a) = a.filter(|a| ty(*a) == "text") else {
        return false;
    };
    let written = write_inlines(w, &[e], c.flags);
    let mut spelled = String::with_capacity(written.len());
    let mut chars = written.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => spelled.push(chars.next().unwrap_or('\\')),
            _ => spelled.push(ch),
        }
    }
    text(a)
        .get(offset..)
        .is_some_and(|rest| rest.starts_with(spelled.as_str()))
}

fn match_text<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    let Some(a) = as_.get(at.j) else {
        return parse_ends_in_text(w, c, es, at, owner);
    };
    // A repair inside the preceding bracketed node can change the parse of
    // this follower, including whether it appears to open a construct.
    if at.vi == 0
        && at.aj == 0
        && at
            .i
            .checked_sub(1)
            .and_then(|i| es.get(i))
            .is_some_and(|prev| {
                matches!(
                    ty(*prev),
                    "inline_footnote" | "inline_extension" | "span" | "link"
                ) && repairs_inside(c, *prev)
            })
    {
        return false;
    }
    if ty(a) != "text" {
        return skip_construct(w, c, e, es, a, at, owner);
    }
    // A prior lost node does not license a later field to disappear silently.
    if !c.losses.is_empty() {
        for name in ["lang", "dir", "metadata", "attrs", "data"] {
            if is_compared(c, e, result_fields(e), name)
                && e.get(name).is_some()
                && a.get(name).is_none()
            {
                c.losses.push((e, Some(String::new())));
                break;
            }
        }
    }
    if !match_characters(w, c, e, a, at, es, owner) {
        return false;
    }
    at.vi < text(e).len() || after_text_node(w, c, es, as_, at, owner)
}

fn step_over<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let Some(&e) = es.get(at.i) else { return false };
    let spelled = write_inlines(w, &[e], c.flags);
    let Some(a) = as_.get(at.j).filter(|a| ty(a) == "text") else {
        return false;
    };
    if spelled.contains('\\')
        || !text(a)
            .get(at.aj..)
            .is_some_and(|r| r.starts_with(spelled.as_str()))
    {
        return false;
    }
    at.aj += spelled.len();
    if at.aj == text(a).len() {
        at.j += 1;
        at.aj = 0;
    }
    at.i += 1;
    true
}

fn comparison_behind_quote(
    prior: Option<V<'_>>,
    before: Option<V<'_>>,
    t: V<'_>,
    at: usize,
    parsed: V<'_>,
) -> bool {
    let neighbor = prior
        .filter(|p| ty(p) == "text")
        .and_then(|p| text(p).as_bytes().last().copied());
    let b = text(t).as_bytes();
    before.is_some_and(|x| {
        ty(x) == "smart_punctuation"
            && matches!(
                s(x, "kind"),
                Some("right_single_quote" | "right_double_quote")
            )
    }) && matches!(neighbor, Some(b'/' | b'-'))
        && ty(parsed) == "smart_punctuation"
        && matches!(
            s(parsed, "kind"),
            Some("not_equal" | "less_than_or_equal" | "greater_than_or_equal")
        )
        && b.get(at).is_some_and(|x| b"!<>".contains(x))
        && b.get(at + 1) == Some(&b'=')
}

fn skip_construct<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    a: V<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    // C2-W-125: behind a content that ended early, the parse can open a construct on the markup of the tree.
    if c.cut {
        return false;
    }
    let prior = at.i.checked_sub(2).and_then(|p| es.get(p)).copied();
    let before = at.i.checked_sub(1).and_then(|p| es.get(p)).copied();
    let quoted = comparison_behind_quote(prior, before, e, at.vi, a);
    let placed = c.escapes.len();
    if quoted {
        escape_at(w, c, e, at.vi + 1);
    } else {
        escape_opener(w, c, e, es, at.i, at.vi, a);
        let read_on: Vec<(usize, usize)> = c
            .escapes
            .get(placed..)
            .unwrap_or(&[])
            .iter()
            .filter(|&&(n, k)| reads_into_closer(owner, n, k))
            .map(|&(n, k)| (id(n), k))
            .collect();
        // As in `escape_reading_brace`, the parse behind the read-on content is not compared.
        c.cut |= !read_on.is_empty();
        c.closers.extend(read_on);
    }
    let placed = c.escapes.get(placed..).unwrap_or(&[]).to_vec();
    c.constructs.extend(placed);
    let Some((start, end)) = span(a) else {
        return false;
    };
    let from = construct_start(e, es, at, a, owner);
    let spelled = spelled_end(w, e, from, end - start, c.flags);
    if !quoted {
        record_capped(c, e, at.vi, spelled, opener_shift(a));
    }
    let Some(stop) = spelled else {
        return false;
    };
    at.vi = stop;
    at.j += 1;
    if at.vi == text(e).len() {
        at.i += 1;
        at.vi = 0;
    }
    true
}

/// C2-I-118: a `[` construct the parse read over text, recorded with the end of the construct in the text
/// (the end of the text where it runs past it) for [`escape_capped_run`].
fn record_capped<'t>(c: &mut Check<'t>, e: N<'t>, from: usize, end: Option<usize>, shift: usize) {
    let b = text(e).as_bytes();
    let mut at = from;
    while matches!(b.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at += shift;
    let marked = c.marks.get(&id(e)).and_then(|m| m.get(&at)) == Some(&true);
    if b.get(at) == Some(&b'[') && marked {
        c.capped.push((e, at, end.unwrap_or(b.len())));
    }
}

/// C2-I-118: past the depth cap the reader pushes no more openers and reads the brackets behind them as text, so
/// a construct opens on the last bracket it pushed. Its escape frees one entry and the next round reads the same
/// construct one bracket later. Where the escape of such an opener is all a round asks, the escapes of every bare
/// `[` of the text up to the end of the construct are placed at once, returned in the order the rounds would place
/// them; the rounds' end trims them back (`trim_capped_runs`).
pub fn escape_capped_run<'t>(w: &Writer<'t>, c: &mut Check<'t>) -> Vec<(N<'t>, usize)> {
    let capped = std::mem::take(&mut c.capped);
    let Some(&(e, opener, stop)) = capped.first() else {
        return Vec::new();
    };
    if c.escapes.len() != 1 || c.retracted.len() + c.forms.len() > 0 {
        return Vec::new();
    }
    if c.escapes
        .first()
        .is_none_or(|&(n, at)| id(n) != id(e) || at != opener)
    {
        return Vec::new();
    }
    let b = text(e).as_bytes();
    let tail = b.get(opener + 1..stop.min(b.len())).unwrap_or(&[]);
    // Only past the depth cap: the text must hold at least as many brackets as the reader pushes.
    if text(e).matches('[').count() < crate::tables::INLINE_DEPTH {
        return Vec::new();
    }
    let mut placed = Vec::new();
    for (k, _) in tail.iter().enumerate().filter(|(_, x)| **x == b'[') {
        let at = opener + 1 + k;
        if escape_at(w, c, e, at) {
            placed.push((e, at));
        }
    }
    placed
}

/// Whether the text `next` can read on into the end of the spelling of `node`: a closing backtick run, a name, or a
/// link tail or label behind a shortcut reference (C2-I-069, C2-I-072).
fn reads_on(node: V<'_>, next: V<'_>) -> bool {
    if has(node, "attrs") {
        return false;
    }
    if matches!(ty(node), "link" | "image") {
        return s(node, "refForm") == Some("shortcut") && text(next).starts_with(['(', '[']);
    }
    matches!(ty(node), "mention" | "tag")
        || (SPAN_TYPES.contains(&ty(node)) && text(next).starts_with('`'))
}

fn move_sigil_escape<'t>(w: &Writer<'t>, c: &mut Check<'t>, next: N<'t>) -> bool {
    let b = text(next).as_bytes();
    if b.first() != Some(&b':') || !is_escaped(w, c, next, 0) {
        return false;
    }
    let mut bracket = 1;
    while b.get(bracket).is_some_and(|&x| is_extension_name_char(x)) {
        bracket += 1;
    }
    if bracket == 1 || b.get(bracket) != Some(&b'[') || is_escaped(w, c, next, bracket) {
        return false;
    }
    c.retracted.push((next, 0));
    mark(c, next, 0, false);
    escape_at(w, c, next, bracket)
}

fn escape_comparison<'t>(w: &Writer<'t>, c: &mut Check<'t>, next: N<'t>) -> bool {
    let b = text(next).as_bytes();
    b.len() >= 2
        && b.first().is_some_and(|x| b"!<>".contains(x))
        && b.get(1) == Some(&b'=')
        && escape_at(w, c, next, 1)
}

fn reads_neighbor<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    i: usize,
    a: V<'_>,
) -> bool {
    let next = text_at(es, i + 1);
    if let Some(n) = next {
        let differ = match e.get("attrs") {
            Some(v) => !same_value(v, a.get("attrs")),
            None => a.get("attrs").is_some(),
        };
        if differ && text(n).starts_with('{') {
            return escape_at(w, c, n, 0);
        }
        if reads_on(e, n) && differing_field(w, c, e, a).is_some() {
            return escape_lengthener(w, c, n);
        }
    }
    if ty(e) != "smart_punctuation"
        || ty(a) != "smart_punctuation"
        || (s(e, "kind") == s(a, "kind") && s(e, "source") == s(a, "source"))
    {
        return false;
    }
    if let Some(n) = next
        && (move_sigil_escape(w, c, n) || escape_comparison(w, c, n) || escape_at(w, c, n, 0))
    {
        return true;
    }
    let before = i.checked_sub(1).and_then(|p| text_at(es, p));
    before.is_some_and(|b| escape_at(w, c, b, text(b).len().saturating_sub(1)))
}

/// C2-W-125 case six: the backslash of a character that lengthens the node before it gives no kind (C2-W-088).
fn escape_lengthener<'t>(w: &Writer<'t>, c: &mut Check<'t>, n: N<'t>) -> bool {
    let placed = escape_at(w, c, n, 0);
    if placed {
        c.own_escapes.insert((id(n), 0));
    }
    placed
}

fn is_lost_code(w: &Writer<'_>, node: Option<V<'_>>) -> bool {
    node.is_some_and(|n| ty(n) == "code" && w.is_lost(n))
}

fn match_node<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
    owner: N<'t>,
) -> bool {
    let Some(a) = as_.get(at.j) else {
        ended_early(w, c, es, at.i, owner);
        return false;
    };
    if ty(a) != ty(e) || at.aj > 0 {
        // C2-W-125: behind a content that ended early the parse reads its neighbors otherwise, which no respelling repairs.
        if c.cut {
            return false;
        }
        if w.is_lost(e) {
            return step_over(w, c, es, as_, at);
        }
        let losses = c.losses.len();
        if respell(w, c, es, at.i) {
            return step_over(w, c, es, as_, at);
        }
        // A confirmed loss may still be followed by another node in the same parsed text.
        return c.losses.len() > losses && step_over(w, c, es, as_, at);
    }
    if is_lost_code(w, es.get(at.i + 1).copied()) {
        at.i += 1;
        while is_lost_code(w, es.get(at.i).copied()) {
            at.i += 1;
        }
        at.j += 1;
        return true;
    }
    if reads_neighbor(w, c, e, es, at.i, a) {
        return false;
    }
    repair_comment_closer(w, c, es, at.i, e, a);
    let outer = std::mem::take(&mut c.cut);
    compare_inline(w, c, e, a);
    c.cut |= outer;
    at.i += 1;
    at.j += 1;
    true
}

fn brackets_before_comment(value: &str) -> Vec<usize> {
    let mut open = Vec::new();
    for (i, &b) in value.as_bytes().iter().enumerate() {
        if b == b'[' {
            open.push(i);
        } else if b == b']' {
            open.pop();
        }
    }
    open
}

fn repair_comment_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    at: usize,
    e: V<'_>,
    a: V<'_>,
) {
    if ty(e) != "comment" || ty(a) != "comment" || s(e, "form") != Some("line") {
        return;
    }
    let before = at.checked_sub(1).and_then(|p| es.get(p)).copied();
    if !text(e).contains(']') && text(a).contains(']') {
        if !repair_bracket_before_comment(w, c, before) {
            repair_brace_before_comment(w, c, es, at);
        }
        return;
    }
    if !text(e).contains(']') || text(a).contains(']') {
        return;
    }
    let Some(b) = before.filter(|b| ty(b) == "text") else {
        return;
    };
    for bracket in brackets_before_comment(text(b)) {
        if escape_at(w, c, b, bracket) {
            return;
        }
    }
}

fn repair_bracket_before_comment<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    before: Option<N<'t>>,
) -> bool {
    let Some(b) = before.filter(|b| ty(b) == "text") else {
        return false;
    };
    let v = text(b);
    if !v.contains("[{*{*") {
        return false;
    }
    if v.rfind('[')
        .and_then(|p| v.get(p..))
        .is_some_and(|r| r.contains("{*"))
    {
        return false;
    }
    v.ends_with([']', '^']) && escape_at(w, c, b, v.len() - 1)
}

fn repair_brace_before_comment<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>], at: usize) {
    for index in (0..at).rev() {
        let Some(&n) = es.get(index) else { continue };
        if is_break(Some(n)) {
            return;
        }
        if ty(n) != "text" {
            continue;
        }
        let b = text(n).as_bytes();
        for brace in (0..b.len().saturating_sub(1)).rev() {
            if b.get(brace) == Some(&b'{')
                && b.get(brace + 1).is_some_and(|x| b"*/-=".contains(x))
                && escape_at(w, c, n, brace)
            {
                return;
            }
        }
    }
}

fn set_anchor(es: &[N<'_>], as_: Arr<'_>, at: &mut Cursor) {
    if at.vi != 0 || at.aj != 0 {
        return;
    }
    if is_break(es.get(at.i).copied()) {
        at.anchor = None;
    } else if let Some((start, _)) = as_.get(at.j).and_then(span) {
        at.anchor = Some(at.i);
        at.anchor_byte = start;
    }
}

fn resync<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let (Some(anchor), Some((_, failed_end))) = (at.anchor, as_.get(at.j).and_then(span)) else {
        return false;
    };
    let mut offset = at.anchor_byte;
    let mut j = at.j;
    let mut k = anchor;
    while let Some(&e) = es.get(k) {
        if is_break(Some(e)) {
            break;
        }
        while as_
            .get(j)
            .is_some_and(|a| span(a).is_none_or(|p| p.0 < offset))
        {
            j += 1;
        }
        if k > at.i
            && offset >= failed_end
            && as_.get(j).and_then(span).map(|p| p.0) == Some(offset)
        {
            at.i = k;
            at.j = j;
            at.vi = 0;
            at.aj = 0;
            return true;
        }
        // The node alone, not as a list of one (C2-W-088, C2-W-090).
        offset += super::inline::write_inline(w, e, c.flags).len();
        k += 1;
    }
    false
}

/// A paragraph can drop leading indentation of one supplied text while its
/// surviving suffix joins the next node. Resume behind the surviving suffix.
fn step_over_lost_text(es: &[N<'_>], as_: Arr<'_>, at: &mut Cursor) -> bool {
    let (Some(&expected), Some(actual)) = (es.get(at.i), as_.get(at.j)) else {
        return false;
    };
    if ty(expected) != "text" || ty(actual) != "text" || at.vi != 0 {
        return false;
    }
    let value = text(expected);
    let kept = value.trim_start_matches([' ', '\t']);
    if kept.len() == value.len()
        || !text(actual)
            .get(at.aj..)
            .is_some_and(|rest| rest.starts_with(kept))
    {
        return false;
    }
    at.i += 1;
    at.aj += kept.len();
    if at.aj == text(actual).len() {
        at.j += 1;
        at.aj = 0;
    }
    true
}

/// A failed comparison on one line cannot hide constructs on a later line of
/// the same paragraph. Resume only at breaks whose source lines still align.
fn resync_next_line<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    at: &mut Cursor,
) -> bool {
    let mut i = at.i + 1;
    while i < es.len() && !is_break(es.get(i).copied()) {
        i += 1;
    }
    let mut j = at.j;
    // Text values may contain line endings that the reader turns into breaks.
    // Those breaks precede the expected sibling break used as the anchor.
    let embedded_breaks: usize = es
        .get(at.i..i.min(es.len()))
        .unwrap_or_default()
        .iter()
        .filter(|node| ty(**node) == "text")
        .map(|node| text(*node).bytes().filter(|byte| *byte == b'\n').count())
        .sum();
    for skipped in 0..=embedded_breaks {
        while j < as_.len() && !is_break(as_.get(j)) {
            j += 1;
        }
        if j == as_.len() {
            return false;
        }
        if skipped < embedded_breaks {
            j += 1;
        }
    }
    let (Some(&expected), Some(actual)) = (es.get(i), as_.get(j)) else {
        return false;
    };
    // The lines count within the run, not by `pos`: the source of the tree and the written group put the
    // paragraph on different lines, and a supplied tree has no positions.
    if ty(expected) != ty(actual)
        || at.expected_lines.before(i, |k| es.get(k).copied())
            != at.actual_lines.before(j, |k| as_.get(k))
    {
        return false;
    }
    if c.changes() == 0 {
        let mut actual_at = at.j;
        for &node in es.get(at.i..i).unwrap_or_default() {
            if let Some(found) = (actual_at..j).find(|&candidate| {
                as_.get(candidate)
                    .is_some_and(|a| super::writer_equal(w, node, a))
            }) {
                actual_at = found + 1;
            } else {
                c.losses.push((node, None));
            }
        }
    }
    // The aligned break can still have fields that the source lost.
    at.i = i;
    at.j = j;
    at.vi = 0;
    at.aj = 0;
    true
}

fn compare_inlines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    written: &[N<'t>],
    as_: Arr<'_>,
    owner: N<'t>,
) {
    if !written.iter().any(|&n| has_no_spelling(w, n)) {
        return compare_written(w, c, written, as_, owner);
    }
    let es = with_lost_content(w, written);
    let before = c.losses.len();
    compare_written(w, c, &es, as_, owner);
    // C2-A-175: the lost node is reported already; what its content reads as is no loss of its own.
    let mut at = before;
    while at < c.losses.len() {
        if c.losses
            .get(at)
            .is_some_and(|(n, _)| w.lost_content.contains(&id(*n)))
        {
            c.losses.remove(at);
        } else {
            at += 1;
        }
    }
}

/// C2-A-175: a lost ruby or small caps, which the writer writes as its content.
pub fn has_no_spelling(w: &Writer<'_>, node: V<'_>) -> bool {
    matches!(ty(node), "ruby" | "small_caps") && w.sp.lost.contains(&id(node))
}

/// `es` with each lost ruby or small caps replaced by its content in written order, nested ones too.
fn with_lost_content<'t>(w: &mut Writer<'t>, es: &[N<'t>]) -> Vec<N<'t>> {
    let mut out = Vec::new();
    for &node in es {
        if !has_no_spelling(w, node) {
            out.push(node);
            continue;
        }
        let content = lost_content(w, node);
        out.extend(with_lost_content(w, &content));
    }
    out
}

fn lost_content<'t>(w: &mut Writer<'t>, node: N<'t>) -> Vec<N<'t>> {
    if ty(node) != "ruby" {
        return refs(children(node));
    }
    let mut out = Vec::new();
    for pair in super::node::list(node, "pairs").unwrap_or_else(Arr::empty) {
        out.extend(
            super::node::list(pair, "base")
                .unwrap_or_else(Arr::empty)
                .iter(),
        );
        out.push(pair_mark(w, pair, "("));
        out.extend(
            super::node::list(pair, "annotation")
                .unwrap_or_else(Arr::empty)
                .iter(),
        );
        out.push(pair_mark(w, pair, ")"));
    }
    out
}

/// C2-A-175: `tree` with each lost ruby or small caps replaced by what its spelling reads as, or `None` where it
/// holds none. Such a node never reads back as itself, so a trial is judged on the tree it can give.
pub fn with_lost_content_read<'t>(w: &mut Writer<'t>, tree: N<'t>) -> Option<Value> {
    let mut changed = false;
    let out = read_lost(w, tree, &mut changed);
    changed.then_some(out)
}

fn read_lost<'t>(w: &mut Writer<'t>, v: V<'t>, changed: &mut bool) -> Value {
    if let Some(items) = v.as_array() {
        let mut out: Vec<Value> = Vec::new();
        for item in items {
            if item.is_object() && has_no_spelling(w, item) {
                *changed = true;
                for read in read_alone(w, item) {
                    push_merged(&mut out, read);
                }
            } else {
                push_merged(&mut out, read_lost(w, item, changed));
            }
        }
        return Value::Array(out);
    }
    if !v.is_object() {
        return v.to_value();
    }
    let mut fields: Vec<(&'t str, V<'t>)> = Vec::new();
    v.each(&mut |key, child| fields.push((key, child)));
    let mut map = serde_json::Map::new();
    for (key, child) in fields {
        map.insert(key.to_string(), read_lost(w, child, changed));
    }
    Value::Object(map)
}

/// Adjacent plain text nodes as the parse gives them, one node.
fn push_merged(out: &mut Vec<Value>, item: Value) {
    if let Some(last) = out.last_mut()
        && is_plain_text(last)
        && is_plain_text(&item)
    {
        let joined = format!(
            "{}{}",
            last.get("value").and_then(Value::as_str).unwrap_or(""),
            item.get("value").and_then(Value::as_str).unwrap_or("")
        );
        *last = serde_json::json!({"type": "text", "value": joined});
        return;
    }
    out.push(item);
}

fn is_plain_text(item: &Value) -> bool {
    item.as_object().is_some_and(|map| {
        map.get("type").and_then(Value::as_str) == Some("text")
            && map
                .keys()
                .all(|k| k == "type" || k == "value" || k == "pos")
    })
}

const LEAD: &str = "a ";

fn read_alone<'t>(w: &mut Writer<'t>, node: N<'t>) -> Vec<Value> {
    // A leading word keeps a spelling that starts like a block opener inline; the space keeps it apart from it.
    let chunk = Chunk::new(format!("{LEAD}{}\n", write_inlines(w, &[node], 0)));
    let doc = chunk.parse(w);
    let read = children(doc).first();
    let mut inlines: Vec<Value> = match read {
        Some(p) if ty(p) == "paragraph" => children(p).iter().map(V::to_value).collect(),
        _ => Vec::new(),
    };
    let lead = inlines
        .first()
        .filter(|f| f.get("type").and_then(Value::as_str) == Some("text"))
        .and_then(|f| f.get("value").and_then(Value::as_str))
        .filter(|v| v.starts_with(LEAD))
        .map(str::to_string);
    let Some(value) = lead else {
        return vec![node.to_value()];
    };
    if value == LEAD {
        inlines.remove(0);
    } else if let Some(Value::Object(first)) = inlines.first_mut() {
        first.insert(
            "value".into(),
            Value::String(value[LEAD.len()..].to_string()),
        );
    }
    inlines
}

/// C2-A-175: a ruby or small caps has no spelling, so its loss alone is no sign of a pass that failed, where the
/// group reads back as its tree with each such node read as its content.
pub fn only_unspelled_lost<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    source: String,
    reported: usize,
) -> bool {
    let mut unspelled = AddrSet::default();
    for block in group {
        unspelled_below(w, block, &mut unspelled);
    }
    let losses = w.sp.losses.get(reported..).unwrap_or(&[]);
    if !losses
        .iter()
        .all(|l| l.node.is_some_and(|n| unspelled.contains(&n)))
    {
        return false;
    }
    let chunk = Chunk::new(source);
    let parsed = children(chunk.parse(w));
    if parsed.len() != group.len() {
        return false;
    }
    group
        .iter()
        .zip(parsed)
        .all(|(e, a)| match with_lost_content_read(w, e) {
            Some(read) => super::node::trees_equal(&read, a),
            None => super::node::trees_equal(e, a),
        })
}

fn unspelled_below(w: &Writer<'_>, v: V<'_>, out: &mut AddrSet<usize>) {
    if let Some(items) = v.as_array() {
        for item in items {
            unspelled_below(w, item, out);
        }
        return;
    }
    if !v.is_object() {
        return;
    }
    if has_no_spelling(w, v) {
        out.insert(id(v));
    }
    v.each(&mut |_, child| unspelled_below(w, child, out));
}

/// The stand-in for a parenthesis of the ruby fallback, which takes no escape.
fn pair_mark<'t>(w: &mut Writer<'t>, pair: N<'t>, mark: &str) -> N<'t> {
    let node = w.stand_in(pair, "ruby", mark);
    w.lost_content.insert(id(node));
    node
}

/// Where the comparison of `es` starts: the parse holds no text for a task box and the blanks behind it.
fn behind_box(c: &Check<'_>, es: &[N<'_>]) -> Cursor {
    let mut at = Cursor::default();
    if c.boxed.is_none() || es.first().map(|n| id(*n)) != c.boxed {
        return at;
    }
    let mut left = "[x]".len();
    while let Some(node) = es.get(at.i).filter(|n| ty(**n) == "text") {
        let value = text(*node).as_bytes();
        let mut end = left.min(value.len());
        left -= end;
        while left == 0 && is_blank(value.get(end)) {
            end += 1;
        }
        if end < value.len() {
            at.vi = end;
            break;
        }
        at.i += 1;
    }
    at
}

fn compare_written<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let outer = c.owner.replace(owner);
    c.note_scan = None;
    let mut at = behind_box(c, es);
    let mut done = false;
    while at.i < es.len() {
        set_anchor(es, as_, &mut at);
        let Some(&e) = es.get(at.i) else { break };
        let more = if ty(e) == "text" {
            match_text(w, c, e, es, as_, &mut at, owner)
        } else {
            match_node(w, c, e, es, as_, &mut at, owner)
        };
        if !more
            && !resync(w, c, es, as_, &mut at)
            && !step_over_lost_text(es, as_, &mut at)
            && !resync_next_line(w, c, es, as_, &mut at)
        {
            if c.stop_node.is_none() {
                c.stop_node = Some(e);
            }
            done = true;
            break;
        }
    }
    if !done && at.j < as_.len() {
        // C2-W-005: the content read on past its end, as its closer paired later. The kind rounds leave it unread;
        // the rounds of the reported openers take the braced form rather than lose the node.
        if !w.kind_escapes
            && matches!(ty(owner), "emphasis" | "strong")
            && has_other_form(w, c, owner)
        {
            change_form(c, owner);
        } else {
            c.losses.push((owner, None));
        }
    }
    c.owner = outer;
}

fn compare_raw<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    let mut probe = Check {
        flags: c.flags,
        identity_v1: c.identity_v1,
        ..Check::default()
    };
    compare_fields(w, &mut probe, e, a);
    if has(e, "children") {
        compare_inlines(w, &mut probe, &refs(children(e)), children(a), e);
    }
    let differs = probe.changes() + probe.losses.len() > 0;
    if differs && c.changes() == 0 {
        change_form(c, e);
    } else if differs {
        c.misaligned = true;
    }
}

fn compare_fields<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    if let Some(field) = differing_field(w, c, e, a) {
        c.losses.push((e, Some(field)));
    }
}

fn compare_inline<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    if super::extension::source_core_equivalent(w, e, Some(a)) {
        return;
    }
    if has(e, "key") && has_other_form(w, c, e) {
        compare_raw(w, c, e, a);
        return;
    }
    compare_fields(w, c, e, a);
    if !has(e, "children") {
        return;
    }
    if matches!(ty(e), "span" | "inline_footnote" | "inline_extension")
        && !super::node::trees_equal(e, a)
    {
        let lone = lone_brackets(w, c, e);
        if !lone.is_empty() {
            for (n, at, nested) in lone {
                c.closers.insert((id(n), at));
                // A `]` inside a mark ended the note inside that mark: a closer, it gives no kind (C2-W-088).
                if nested && text(n).as_bytes().get(at) == Some(&b']') {
                    c.trials.push((n, at));
                }
            }
            return;
        }
    }
    let outer = c.flags;
    c.flags = content_flags(c, e);
    compare_inlines(w, c, &refs(children(e)), children(a), e);
    c.flags = outer;
}

fn block_mismatch<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) {
    c.misaligned = true;
    if matches!(ty(e), "paragraph" | "line") && !children(e).is_empty() {
        escape_line_start(w, c, &refs(children(e)), 0, e);
    } else {
        c.losses.push((e, None));
    }
}

fn missing_block<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>) {
    let first = if matches!(ty(e), "paragraph" | "line") {
        children(e).first()
    } else {
        None
    };
    if let Some(f) = first.filter(|f| ty(f) == "text" && ends_line_with_cr(text(f), 0)) {
        lose_value(c, f, past_blanks(text(f), 0));
        return;
    }
    if matches!(ty(e), "paragraph" | "line") && !children(e).is_empty() {
        escape_line_start(w, c, &refs(children(e)), 0, e);
    } else if has_other_form(w, c, e) {
        change_form(c, e);
    } else {
        c.losses.push((e, None));
    }
}

fn has_span_marks(table: V<'_>) -> bool {
    children(table).iter().any(|g| {
        ty(g) != "comment"
            && children(g)
                .iter()
                .any(|r| ty(r) == "table_row" && children(r).iter().any(|cell| has(cell, "span")))
    })
}

fn table_rows(table: V<'_>) -> impl Iterator<Item = V<'_>> {
    children(table)
        .iter()
        .filter(|g| ty(*g) != "comment")
        .flat_map(|g| children(g).iter())
        .filter(|r| ty(*r) == "table_row")
}

fn same_groups(e: V<'_>, a: V<'_>) -> bool {
    let (es, as_) = (children(e), children(a));
    es.len() == as_.len()
        && es
            .iter()
            .zip(as_)
            .all(|(g, o)| ty(g) == ty(o) && children(g).len() == children(o).len())
}

/// C2-B-169, C2-B-178: a text backtick can split a header row at a pipe of a code span, which takes the row out of
/// the head. Its cells then ask for the escape. False, with nothing asked for, where they ask for none.
fn compare_regrouped<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    if same_groups(e, a) {
        return false;
    }
    let (changes, losses, misaligned) = (c.changes(), c.losses.len(), c.misaligned);
    for (row, parsed) in table_rows(e).zip(table_rows(a)) {
        compare_block(w, c, row, parsed);
    }
    if c.changes() > changes {
        return true;
    }
    c.losses.truncate(losses);
    c.misaligned = misaligned;
    false
}

fn compare_slots<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    match (title(e), title(a)) {
        (Some(t), parsed) => compare_inlines(w, c, &refs(t), parsed.unwrap_or_else(Arr::empty), e),
        (None, Some(_)) => c.losses.push((e, Some("title".into()))),
        (None, None) => {}
    }
    match (caption(e), caption(a)) {
        (Some(x), Some(y)) => {
            compare_block(w, c, x, y);
        }
        (Some(x), None) => c.losses.push((x, None)),
        (None, Some(_)) => c.losses.push((e, Some("caption".into()))),
        (None, None) => {}
    }
}

/// C2-W-088: an attribute line consumed by the next paragraph is a reported block opener.
/// Reporting its line kind lets the round escape every brace line of this leaf block.
fn attribute_line(value: &str) -> bool {
    let mut end = 0;
    while let Some((block, next)) = crate::attr::parse_block(value, end) {
        if block.empty {
            break;
        }
        end = next;
    }
    end != 0 && end == value.len()
}

fn report_consumed_attribute_line<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    a: V<'_>,
) -> usize {
    if ty(e) != "paragraph" || ty(a) != "paragraph" || has(e, "attrs") || !has(a, "attrs") {
        return 0;
    }
    let content = children(e);
    let (Some(first), Some(second)) = (content.get(0), content.get(1)) else {
        return 0;
    };
    if ty(first) != "text" || ty(second) != "soft_break" {
        return 0;
    }
    if !attribute_line(text(first)) {
        return 0;
    }
    escape_line_start(w, c, &refs(content), 0, e);
    // The parse took these text and break nodes as block attributes. Compare only the
    // surviving paragraph text so an attribute key is not mistaken for an inline opener.
    let mut from = 2;
    while let (Some(first), Some(second)) = (content.get(from), content.get(from + 1)) {
        if ty(first) != "text" || ty(second) != "soft_break" || !attribute_line(text(first)) {
            break;
        }
        from += 2;
    }
    from
}

/// C2-B-046: the parse read a task box at the start of the item `e`, which has none. The opening bracket of its text
/// takes the backslash and gives the kind `[` (C2-W-088), and the comparison of that text starts behind the box.
/// False where there is no such box.
fn escape_task_box<'t>(w: &Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    if ty(e) != "list_item" || has(e, "task") || !has(a, "task") {
        return false;
    }
    let lead = children(e)
        .first()
        .and_then(|block| children(block).first())
        .filter(|t| ty(*t) == "text" && text(*t).starts_with('['));
    let Some(lead) = lead.filter(|t| escape_at(w, c, *t, 0)) else {
        return false;
    };
    c.boxed = Some(id(lead));
    c.misaligned = true;
    true
}

fn compare_children<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    // C2-N-081: the children of an include are a result of its expansion, which the source does not hold.
    if ty(e) == "include" || (ty(e) == "table" && compare_regrouped(w, c, e, a)) {
        return;
    }
    compare_blocks(w, c, children(e), children(a), e);
}

fn compare_block<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) -> bool {
    if w.is_lost(e) || super::extension::source_core_equivalent(w, e, Some(a)) {
        return true;
    }
    if ty(e) != ty(a) {
        block_mismatch(w, c, e);
        return false;
    }
    let marks = c.span_marks;
    let flags = c.flags;
    if ty(e) == "table" {
        c.span_marks = has_span_marks(e) || has_span_marks(a);
    }
    if ty(e) == "table_cell" {
        c.flags |= IN_CELL;
    }
    let consumed = report_consumed_attribute_line(w, c, e, a);
    if !escape_task_box(w, c, e, a) {
        compare_fields(w, c, e, a);
    }
    // A content that ended early in another block keeps nothing of this one from being compared.
    c.cut = false;
    if is_inline_parent(e) {
        let outer_node = c.stop_node.take();
        let expected = refs(children(e));
        compare_inlines(
            w,
            c,
            expected.get(consumed..).unwrap_or_default(),
            children(a),
            e,
        );
        // The rounds of the reported escapes only (C2-W-088) keep to the comparison's own reports.
        if w.report_behind && w.kind_escapes && matches!(ty(e), "paragraph" | "cell_paragraph") {
            report_unheld(w, c, e, a);
        }
        c.stop_node = outer_node.or(c.stop_node);
    } else {
        compare_children(w, c, e, a);
    }
    compare_slots(w, c, e, a);
    c.span_marks = marks;
    c.flags = flags;
    true
}

/// A text of the tree as written in a paragraph: its node, the node holding it, and the byte range of its spelling
/// in the paragraph's content.
struct WrittenText<'t> {
    node: N<'t>,
    owner: N<'t>,
    start: usize,
    end: usize,
}

/// Where the tree's inline nodes stand in the written content of a paragraph.
#[derive(Default)]
struct WrittenMap<'t> {
    texts: Vec<WrittenText<'t>>,
    /// The type and content offset of each other inline node.
    held: HashSet<(&'t str, usize)>,
    /// The content span of each mapped node, by id.
    spans: HashMap<usize, (usize, usize)>,
}

/// Nesting past this depth is not mapped: each level writes its subtree again.
const MAP_DEPTH: usize = 64;

fn map_written<'t>(
    w: &mut Writer<'t>,
    owner: N<'t>,
    nodes: &[N<'t>],
    content: &str,
    (from, to): (usize, usize),
    (flags, depth): (u32, usize),
    out: &mut WrittenMap<'t>,
) {
    let mut at = from;
    for &n in nodes {
        let spelled = super::inline::write_inline(w, n, flags);
        if spelled.is_empty() {
            continue;
        }
        let Some(start) = content
            .get(at..to)
            .and_then(|rest| rest.find(spelled.as_str()))
            .map(|p| p + at)
        else {
            return;
        };
        let end = start + spelled.len();
        at = end;
        out.spans.insert(id(n), (start, end));
        match ty(n) {
            "text" => out.texts.push(WrittenText {
                node: n,
                owner,
                start,
                end,
            }),
            "soft_break" | "hard_break" => {}
            t => {
                out.held.insert((t, start));
                if depth < MAP_DEPTH && is_inline_parent(n) {
                    let kids = refs(children(n));
                    map_written(w, n, &kids, content, (start, end), (flags, depth + 1), out);
                }
            }
        }
    }
}

/// The byte of the value of `t` that its spelling holds at content offset `at`, where it is one; a backslash the
/// writer added is none.
fn value_offset(content: &str, t: &WrittenText<'_>, at: usize) -> Option<usize> {
    let value = text(t.node).as_bytes();
    let spelled = content.as_bytes().get(t.start..t.end)?;
    let (mut vi, mut si) = (0, 0);
    while si < spelled.len() && vi < value.len() {
        if spelled.get(si) == value.get(vi) {
            if t.start + si == at {
                return Some(vi);
            }
            vi += 1;
        }
        si += 1;
    }
    None
}

/// Reports the openers `unheld` of an earlier comparison of the same round in `c`.
pub fn report_again<'t>(w: &Writer<'t>, c: &mut Check<'t>, unheld: &[(N<'t>, usize)]) {
    for &(n, at) in unheld {
        if escape_at(w, c, n, at) {
            c.constructs.push((n, at));
        }
    }
}

/// C2-W-088: report every unheld construct in the parsed leaf, including
/// nested constructs beyond the comparison's first mismatch.
fn report_unheld<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, a: V<'_>) {
    let (Some(source), Some((start, _))) = (c.source.clone(), span(a))
    else {
        return;
    };
    let content = super::inline::write_content(w, &refs(children(e)), c.flags);
    let Some(lines) = content_lines(&source, start, &content) else {
        return;
    };
    let mut map = WrittenMap::default();
    let kids = refs(children(e));
    map_written(
        w,
        e,
        &kids,
        &content,
        (0, content.len()),
        (c.flags, 0),
        &mut map,
    );
    let mut pending: Vec<V<'_>> = children(a).iter().collect();
    pending.reverse();
    while let Some(node) = pending.pop() {
        pending.extend(children(node).iter().collect::<Vec<_>>().into_iter().rev());
        match unheld_opener(&map, &lines, &content, node, 0) {
            Some((x, offset)) => {
                if !reads_into_closer(x.owner, x.node, offset) && escape_at(w, c, x.node, offset) {
                    c.constructs.push((x.node, offset));
                    c.unheld.push((x.node, offset));
                }
            }
            None => {}
        }
    }
}

/// Each line of the written `content` of a paragraph behind the prefix its line of `source` holds, from the
/// paragraph's `start`: (content offset, source offset). `None` where a line is not there.
fn content_lines(source: &str, start: usize, content: &str) -> Option<Vec<(usize, usize)>> {
    let mut lines = Vec::new();
    let mut line_start = source
        .get(..start)
        .and_then(|b| b.rfind('\n'))
        .map_or(0, |p| p + 1);
    let mut content_at = 0;
    for part in content.split('\n') {
        let line_end = source
            .get(line_start..)
            .and_then(|r| r.find('\n'))
            .map_or(source.len(), |p| p + line_start);
        let line = source.get(line_start..line_end)?;
        if !line.ends_with(part) {
            return None;
        }
        lines.push((content_at, line_end - part.len()));
        content_at += part.len() + 1;
        line_start = line_end + 1;
    }
    Some(lines)
}

/// The content offset of source offset `at`, where a line of [`content_lines`] holds it.
fn to_content(lines: &[(usize, usize)], content: &str, at: usize) -> Option<usize> {
    let k = lines.partition_point(|&(_, s)| s <= at).checked_sub(1)?;
    let &(c_at, s_at) = lines.get(k)?;
    let next = lines
        .get(k + 1)
        .map_or(content.len(), |&(n, _)| n.saturating_sub(1));
    let off = c_at + (at - s_at);
    (off < next.max(c_at + 1)).then_some(off)
}

/// The tree text and value offset of the opener of the parse node `node`, where it opens at or behind `behind` on a
/// text the round wrote and the tree holds no node of its type there.
fn unheld_opener<'m, 't>(
    map: &'m WrittenMap<'t>,
    lines: &[(usize, usize)],
    content: &str,
    node: V<'_>,
    behind: usize,
) -> Option<(&'m WrittenText<'t>, usize)> {
    let t = ty(node);
    if matches!(t, "text" | "soft_break") {
        return None;
    }
    let at = span(node)
        .and_then(|(s, _)| to_content(lines, content, s))
        .filter(|&at| at >= behind && !map.held.contains(&(t, at)))?;
    let owner_of = |at: usize| {
        let k = map
            .texts
            .partition_point(|x| x.start <= at)
            .checked_sub(1)?;
        let x = map.texts.get(k).filter(|x| at < x.end)?;
        Some((x, value_offset(content, x, at)?))
    };
    let shift = opener_shift(node);
    owner_of(at + shift).or_else(|| (shift > 0).then(|| owner_of(at)).flatten())
}

fn read_starts(
    node: V<'_>,
    offset: i64,
    paragraphs: &mut AddrSet<usize>,
    lines: &mut AddrSet<i64>,
    first_div_line: &mut Option<i64>,
) {
    for block in children(node) {
        if let (Some(line), Some(col)) = (
            super::node::pos_field(block, "startLine"),
            super::node::pos_field(block, "startColumn"),
        ) {
            // A paragraph created under a div can begin at an attachment marker
            // after earlier fence repairs. That marker still needs its own
            // line escape when the surrounding div is rewritten (CC-1565).
            let attached_paragraph = ty(block) == "paragraph"
                && first_div_line.is_some()
                && children(block).first().is_some_and(|n| {
                    ty(n) == "text" && text(n).trim_end_matches([' ', '\t']) == "+"
                });
            if ty(block) != "paragraph" || attached_paragraph {
                lines.insert(line - offset);
            }
            if ty(block) == "div" {
                *first_div_line =
                    Some(first_div_line.map_or(line - offset, |first| first.min(line - offset)));
            }
            if ty(block) == "paragraph"
                && let (Ok(l), Ok(cc)) = (usize::try_from(line - offset), usize::try_from(col - 1))
            {
                paragraphs.insert(l * PLACE_COLUMNS + cc);
            }
        }
        if !is_inline_parent(block) {
            read_starts(block, offset, paragraphs, lines, first_div_line);
        }
        if let Some(cap) = caption(block) {
            read_starts(cap, offset, paragraphs, lines, first_div_line);
        }
    }
}

/// The text of the run of text nodes starting at `nodes[from]`: one source line may be split over several.
fn run_text<'a>(nodes: &[V<'a>], from: usize) -> std::borrow::Cow<'a, str> {
    let Some(first) = text_at(nodes, from) else {
        return "".into();
    };
    if text_at(nodes, from + 1).is_none() {
        return text(first).into();
    }
    let mut k = from;
    let mut joined = String::new();
    while let Some(n) = text_at(nodes, k) {
        joined.push_str(text(n));
        k += 1;
    }
    joined.into()
}

/// Escapes the block opener of the text run at `nodes[from]`, best offset first (C2-W-090, C2-W-092).
fn escape_run_opener<'t>(w: &Writer<'t>, c: &mut Check<'t>, nodes: &[N<'t>], from: usize) -> bool {
    escape_run_opener_at(w, c, nodes, from).is_some()
}

/// [`escape_run_opener`], giving the offset in the run that took the backslash.
fn escape_run_opener_at<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> Option<usize> {
    opener_offsets(&run_text(nodes, from))
        .into_iter()
        .find(|&at| run_offset(nodes, from, at).is_some_and(|(n, k)| escape_at(w, c, n, k)))
}

/// C2-W-088: "A block opener behind the marker of another block on the same line ... take[s] its own escape and
/// give[s] no kind." Each block the parse of the line starts behind `mark` takes a backslash at the character
/// C2-W-090 escapes: the delimiter of an alphanumeric marker, the second hyphen of a hyphen run.
fn escape_nested_openers<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    mark: usize,
) {
    if exhausted(w) {
        return;
    }
    let run = run_text(nodes, from);
    let line = run.split('\n').next().unwrap_or("");
    if line.len() <= mark + 1 {
        return;
    }
    let mut source = line.to_string();
    if line.len() == run.len() {
        let mut k = from;
        while text_at(nodes, k).is_some() {
            k += 1;
        }
        rest_of_line(nodes.get(k..).unwrap_or(&[]), &mut source);
    }
    source.push('\n');
    let chunk = Chunk::new(source);
    let mut starts = Vec::new();
    block_starts(chunk.read(w, None), line.len(), &mut starts);
    let b = line.as_bytes();
    for start in starts {
        if start <= mark {
            continue;
        }
        let mut at = start;
        if b.get(at).is_some_and(u8::is_ascii_alphanumeric) {
            while b.get(at).is_some_and(|x| !x.is_ascii_punctuation()) {
                at += 1;
            }
        } else if line.get(at..).is_some_and(|r| r.starts_with("--")) {
            at += 1;
        }
        if let Some((n, k)) = run_offset(nodes, from, at)
            && escape_at(w, c, n, k)
        {
            c.own_escapes.insert((id(n), k));
        }
    }
}

/// The rest of a line behind its first text run, as far as the line test needs it (C2-B-118, C2-B-166): a verbatim
/// node by its spelling, a paired span by its mark and text, another node by a letter. A node it cannot tell ends the
/// rest with a letter.
fn rest_of_line(nodes: &[N<'_>], out: &mut String) {
    for &n in nodes {
        if is_break(Some(n)) {
            return;
        }
        if ty(n) == "text" {
            match text(n).split_once('\n') {
                Some((head, _)) => return out.push_str(head),
                None => out.push_str(text(n)),
            }
            continue;
        }
        if !spell_on_line(n, out) {
            out.push('x');
            return;
        }
    }
}

/// Attributes follow a node, so they cannot make a fence behind it valid; they are left out.
fn spell_on_line(n: N<'_>, out: &mut String) -> bool {
    let code = || {
        n.get("value")
            .and_then(V::as_str)
            .map(super::inline::code_span)
    };
    match ty(n) {
        "code" => code().is_some_and(|c| {
            out.push_str(&c);
            true
        }),
        "math" => code().is_some_and(|c| {
            out.push_str(if super::node::flag(n, "display") {
                "$$"
            } else {
                "$"
            });
            out.push_str(&c);
            true
        }),
        "literal_inline" => code().is_some_and(|c| {
            out.push('!');
            out.push_str(&c);
            true
        }),
        t if t != "link" && t != "span" && closing_mark(t).is_some_and(|m| m != b']') => {
            let Some(m) = closing_mark(t) else {
                return false;
            };
            out.push(char::from(m));
            let start = out.len();
            if !span_text(n, out) {
                out.truncate(start);
                return false;
            }
            if let Some(head) = out.get(start..).and_then(|inner| inner.find('\n')) {
                out.truncate(start + head);
                return true;
            }
            out.push('x');
            true
        }
        _ => {
            !holds_tick(n) && {
                out.push('x');
                true
            }
        }
    }
}

/// The text a paired span holds, a break as a line feed and other markup as `x`; false where a verbatim node or a
/// node holding a backtick stands in it.
fn span_text(n: N<'_>, out: &mut String) -> bool {
    for &child in &refs(children(n)) {
        match ty(child) {
            "text" => out.push_str(text(child)),
            "soft_break" | "hard_break" => out.push('\n'),
            "code" | "math" | "literal_inline" | "raw_inline" => return false,
            _ if has(child, "children") => {
                if !span_text(child, out) {
                    return false;
                }
            }
            _ if holds_tick(child) => return false,
            _ => out.push('x'),
        }
    }
    true
}

fn holds_tick(n: N<'_>) -> bool {
    let mut tick = false;
    n.each(&mut |_, v| {
        tick = tick || v.as_str().is_some_and(|s| s.contains('`'));
    });
    tick || refs(children(n)).iter().any(|&c| holds_tick(c))
}

/// The offsets below `len` where a block of `node` other than a paragraph starts.
fn block_starts(node: V<'_>, len: usize, starts: &mut Vec<usize>) {
    for block in children(node) {
        let Some((start, _)) = span(block).filter(|&(start, _)| start < len) else {
            continue;
        };
        if ty(block) != "paragraph" {
            starts.push(start);
        }
        // C2-W-088: a row has the line kind `|`; its cells open no block of their own.
        if !is_inline_parent(block) && ty(block) != "table" {
            block_starts(block, len, starts);
        }
    }
}

fn has_opener_shape(nodes: &[V<'_>], from: usize) -> bool {
    let Some(n) = nodes.get(from) else {
        return false;
    };
    if ty(n) != "text" {
        return true;
    }
    let v = run_text(nodes, from);
    let v = v.as_ref();
    match v.as_bytes().first() {
        None => false,
        Some(b) => !b.is_ascii_alphanumeric() || opener_offsets(v).len() > 1,
    }
}

/// Whether an escape was already asked in the text run at `nodes[from]`.
fn is_pending(c: &Check<'_>, nodes: &[V<'_>], from: usize) -> bool {
    let mut k = from;
    while let Some(n) = text_at(nodes, k) {
        if c.marks.contains_key(&id(n)) {
            return true;
        }
        k += 1;
    }
    false
}

fn visit_lines<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    line: &mut i64,
    lines: &AddrSet<i64>,
    first_div_line: Option<i64>,
    owner: N<'t>,
) {
    for (at, &node) in nodes.iter().enumerate() {
        if has(node, "children") {
            visit_lines(
                w,
                c,
                &refs(children(node)),
                line,
                lines,
                first_div_line,
                owner,
            );
        }
        if !is_break(Some(node)) {
            continue;
        }
        *line += 1;
        let later_div_fence = first_div_line.is_some_and(|first| *line >= first)
            && nodes
                .get(at + 1)
                .is_some_and(|n| ty(*n) == "text" && text(*n).starts_with(":::"));
        if (lines.contains(line) || later_div_fence)
            && has_opener_shape(nodes, at + 1)
            && !is_pending(c, nodes, at + 1)
        {
            escape_line_start(w, c, nodes, at + 1, owner);
        }
    }
}

fn escape_opener_lines<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    place: usize,
    paragraphs: &AddrSet<usize>,
    lines: &AddrSet<i64>,
    first_div_line: Option<i64>,
) {
    let top = refs(children(e));
    if !paragraphs.contains(&place) && has_opener_shape(&top, 0) && !is_pending(c, &top, 0) {
        escape_line_start(w, c, &top, 0, e);
    }
    let mut line = i64::try_from(place / PLACE_COLUMNS).unwrap_or(0);
    visit_lines(w, c, &top, &mut line, lines, first_div_line, e);
}

/// After a block read back as another block, finds the other lines of the group that opened a block (C2-W-092).
pub fn escape_openers<'t>(w: &Writer<'t>, c: &mut Check<'t>, parsed: V<'_>, offset: i64) {
    if !c.misaligned {
        return;
    }
    let mut paragraphs = AddrSet::default();
    let mut lines = AddrSet::default();
    let mut first_div_line = None;
    read_starts(
        parsed,
        offset,
        &mut paragraphs,
        &mut lines,
        &mut first_div_line,
    );
    for &(node, place) in &w.starts.clone() {
        if !has(node, "attrs") && !has(node, "lang") {
            escape_opener_lines(w, c, node, place, &paragraphs, &lines, first_div_line);
        }
    }
}

/// Whether `e` was reported lost, or its inlines hold a lost soft break whose blank line split it (C2-W-124).
/// No spelling repairs either, and the loss is already reported at the node.
fn lost_or_split(w: &Writer<'_>, e: V<'_>) -> bool {
    w.is_lost(e) || holds_lost_break(w, e)
}

fn holds_lost_break(w: &Writer<'_>, e: V<'_>) -> bool {
    super::node::is_inline_parent(e)
        && children(e)
            .iter()
            .any(|n| (ty(n) == "soft_break" && w.is_lost(n)) || holds_lost_break(w, n))
}

/// Compares the blocks `es` of `owner`, as they were written, with their parse `as_`.
pub fn compare_blocks<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) {
    let before = c.changes();
    for (e, a) in es.iter().zip(as_) {
        if !compare_block(w, c, e, a) {
            return;
        }
    }
    if es.len() == as_.len() || c.changes() > before || es.iter().any(|e| lost_or_split(w, e)) {
        return;
    }
    c.misaligned = true;
    let missing = es.get(as_.len());
    if let (true, Some(m)) = (ty(owner) == "line_block", missing) {
        escape_line_start(w, c, &refs(children(m)), 0, m);
    } else if let (true, Some(m)) = (es.len() > as_.len(), missing) {
        missing_block(w, c, m);
    } else {
        c.losses.push((owner, None));
    }
}

#[cfg(test)]
mod probe_batch_takes_test {
    use super::*;

    #[test]
    fn across_closer_rejects_an_earlier_caret_pair_candidate() {
        let nodes = [
            serde_json::json!({"type":"text","value":"["}),
            serde_json::json!({"type":"text","value":"^["}),
            serde_json::json!({"type":"text","value":"["}),
        ];
        let candidates = [
            (V::Json(&nodes[0]), 0),
            (V::Json(&nodes[1]), 1),
            (V::Json(&nodes[2]), 0),
        ];
        let mut own = AddrSet::default();
        own.insert(id(V::Json(&nodes[1])));
        let across = Takes::Across {
            closer: 0,
            word: 0,
            own,
            mark: None,
            note: true,
        };
        assert!(!batch_candidates_taken(&across, &candidates, 2));
        assert!(batch_candidates_taken(&Takes::All, &candidates, 2));
    }
}

#[cfg(test)]
mod resync_break_test {
    use super::*;

    #[test]
    fn aligned_break_fields_are_checked_after_an_earlier_loss() {
        let expected = [
            serde_json::json!({"type":"text","value":"before"}),
            serde_json::json!({"type":"soft_break","dir":"rtl"}),
            serde_json::json!({"type":"text","value":"after"}),
        ];
        let actual = [
            serde_json::json!({"type":"text","value":"different"}),
            serde_json::json!({"type":"soft_break","pos":{"startLine":1,"endLine":2,"startColumn":7,"endColumn":1,"startOffset":6,"endOffset":7}}),
            serde_json::json!({"type":"text","value":"after"}),
        ];
        let owner = serde_json::json!({"type":"paragraph"});
        let nodes: Vec<_> = expected.iter().map(V::Json).collect();
        let pool = typed_arena::Arena::new();
        let mut writer = Writer::new(&pool, false);
        let mut check = Check::default();
        compare_inlines(
            &mut writer,
            &mut check,
            &nodes,
            Arr::Json(&actual),
            V::Json(&owner),
        );
        assert!(check.losses.iter().any(|(node, field)| {
            id(*node) == id(V::Json(&expected[1])) && field.as_deref() == Some("dir")
        }));
    }
}

#[cfg(test)]
mod caret_link_test {
    use super::*;

    #[test]
    fn the_typed_walk_finds_the_caret_links_the_slot_walk_finds() {
        for (src, expected) in [
            ("^[\\] [^](u)\n", true),
            ("| a [\\^ b](u) | c |\n", true),
            ("> - x [\\^](u)\n", true),
            ("| a | b |\n^ cap [\\^](u)\n", true),
            ("[^a](u) [b](u) [^b][n]\n\n[n]: /x\n", false),
            (
                "{table aligns=left}\n```csv\nA,B\n^,x\n```\n^ Stock\n",
                false,
            ),
        ] {
            let arena = crate::Arena::for_input(src);
            let doc = crate::parse_resolved_in(src, &crate::Options::default(), &arena)
                .unwrap_or_default();
            let typed = holds_caret_link(V::Doc(&doc));
            let json = super::super::parse_plain(src).unwrap_or_default();
            assert_eq!(typed, holds_caret_link(V::Json(&json)), "{src:?}");
            assert_eq!(typed, expected, "{src:?}");
        }
    }
}
