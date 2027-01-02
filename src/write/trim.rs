//! C2-W-151: spaces and tabs that would end a source line in text are insignificant. The writer
//! writes a copy of a supplied tree without them, before a soft break and at the end of the content
//! of a line holder, and without the text nodes that hold nothing else; a loss path of the copy is
//! mapped back to the supplied tree. A wrapper that is not written does not count as something behind
//! the text (C2-W-022, carve#8641).

use super::TEXT_AT;
use super::facts::Entry;
use super::grammar;
use super::node::slot_paths;
use crate::api::json_payload::copy_tree;
use crate::ast::NodeKind;
use crate::view::JsonTree;
use serde_json::Value;
use std::collections::HashMap;

/// The block nodes whose inline content ends at a line end.
const LINE_HOLDERS: &[&str] = &[
    "paragraph",
    "heading",
    "definition_term",
    "cell_paragraph",
    "line",
    "citation_definition",
    "snippet_definition",
];

/// The copy of the tree, and for each list it removed nodes from, by its pointer in the supplied
/// tree, the supplied index of each node it keeps.
pub struct Trimmed {
    pub doc: Value,
    pub(super) paths: PathMap,
}

/// Maps paths after line-end text nodes have been removed.
#[derive(Default)]
pub(super) struct PathMap {
    pub(super) kept: HashMap<String, Vec<usize>>,
    /// The cuts inside the value of each text, by its pointer in the supplied tree.
    pub(super) cuts: HashMap<String, Vec<Cut>>,
    /// Whether the tree lost any space or tab. One at the end of a text moves no path.
    pub(super) is_changed: bool,
}

/// Bytes removed inside a text: `len` of them before the byte `at` of the trimmed value.
#[derive(Clone, Copy)]
pub(super) struct Cut {
    at: usize,
    len: usize,
}

/// The value of a text without its line-end spaces and tabs.
pub(super) struct TrimmedText {
    pub(super) value: String,
    pub(super) cuts: Vec<Cut>,
}

/// The copy without line-end spaces and tabs of text, or `None` where the tree has none.
/// `delimited` says whether the table at a pointer is written in a delimited form, where a cell
/// keeps them as data (C2-W-066) while its caption is still trimmed.
#[cfg(test)]
pub fn trim(doc: &Value, delimited: &dyn Fn(&Value, &str) -> bool) -> Option<Trimmed> {
    trim_with(doc, delimited, None)
}

/// [`trim`] with [`has_spaced_text`] of `doc` where the caller already knows it.
pub fn trim_with(
    doc: &Value,
    delimited: &dyn Fn(&Value, &str) -> bool,
    spaced: Option<bool>,
) -> Option<Trimmed> {
    if !spaced.unwrap_or_else(|| has_spaced_text(doc)) || !has_trim_target(doc) {
        return None;
    }
    let mut copy = copy_tree(doc);
    let mut run = Run {
        delimited,
        removed: HashMap::new(),
        cuts: HashMap::new(),
        line_ends: LineEnds::Text,
    };
    trim_node(&mut copy, "", Behind::Content, &mut run);
    let cuts = run.cuts;
    let kept = (run.removed)
        .into_iter()
        .map(|(list, gone)| {
            let keep = (0..len_at(doc, &list))
                .filter(|k| !gone.contains(k))
                .collect();
            (list, keep)
        })
        .collect();
    Some(Trimmed {
        doc: copy,
        paths: PathMap {
            kept,
            cuts,
            is_changed: true,
        },
    })
}

fn len_at(doc: &Value, pointer: &str) -> usize {
    doc.pointer(pointer)
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// Whether a text node below `value` holds a space or tab that can end a line, which every trim target does.
pub(super) fn has_spaced_text(value: &Value) -> bool {
    crate::view::json_any_text(value, &spaced)
}

/// Whether `text` ends in a space or tab or holds one before a line feed or a CR at its end.
pub(super) fn spaced(text: &str) -> bool {
    text.ends_with([' ', '\t']) || spaced_cr(text) || spaced_line(text)
}

/// Whether a space or tab stands before the CR that ends `text`.
fn spaced_cr(text: &str) -> bool {
    text.strip_suffix('\r')
        .is_some_and(|line| line.ends_with([' ', '\t']))
}

/// Whether `source` holds a space or tab before a CR alone, which a parse keeps in the text of its line.
pub(super) fn holds_spaced_cr(source: &str) -> bool {
    let bytes = source.as_bytes();
    memchr::memchr_iter(b'\r', bytes).any(|at| {
        bytes.get(at + 1) != Some(&b'\n')
            && matches!(
                at.checked_sub(1).and_then(|i| bytes.get(i)),
                Some(b' ' | b'\t')
            )
    })
}

/// Whether `text` holds a space or tab before a line feed, with or without a CR between them.
fn spaced_line(text: &str) -> bool {
    text.match_indices('\n').any(|(at, _)| {
        let line = text.get(..at).unwrap_or_default();
        line.strip_suffix('\r')
            .unwrap_or(line)
            .ends_with([' ', '\t'])
    })
}

/// Nodes that a walk has not reached yet, each with what stands behind it in its line.
type Open<'t, J> = Vec<(&'t J, Behind)>;

/// Check the same line positions that `trim_list` can change before copying a tree.
pub(super) fn has_trim_target<J: JsonTree>(root: &J) -> bool {
    let mut open = vec![(root, Behind::Content)];
    while let Some((node, line_end)) = open.pop() {
        let slots = Slots::of(node, line_end);
        let paths = slot_paths(NodeKind::from_name(kind(node)));
        if paths
            .iter()
            .any(|path| has_path_target(node, path, slots.ends_line(path), &mut open))
        {
            return true;
        }
    }
    false
}

/// Whether the line ends behind the content of each slot of a node.
#[derive(Clone, Copy)]
enum Slots {
    /// No slot, or only the children of a line holder.
    Block(bool),
    /// C2-A-175: the slot that a node without a spelling is written as.
    Transparent(&'static str, Behind),
}

impl Slots {
    fn of<J: JsonTree>(node: &J, line_end: Behind) -> Self {
        match unwritten_wrapper(node) {
            Some(slot) => Self::Transparent(slot, line_end),
            None => Self::Block(LINE_HOLDERS.contains(&kind(node))),
        }
    }

    fn ends_line(self, path: &[String]) -> Behind {
        let [only] = path else {
            return Behind::Content;
        };
        match self {
            Self::Block(holder) => Behind::line_where(holder && only == "children"),
            Self::Transparent(slot, line_end) if only == slot => line_end,
            Self::Transparent(..) => Behind::Content,
        }
    }
}

/// C2-A-175, C2-X-023: the slot whose content stands for `node`, which has no spelling of its own.
fn unwritten_wrapper<J: JsonTree>(node: &J) -> Option<&'static str> {
    match kind(node) {
        "small_caps" => Some("children"),
        "inline_extension" => {
            let name = node.field("name").and_then(J::string)?;
            (name.contains('.') && node.field("source").is_none()).then(|| {
                if node.field("fallback").is_some() {
                    "fallback"
                } else {
                    "children"
                }
            })
        }
        _ => None,
    }
}

/// What the end of the line takes from a text (C2-W-016, C2-W-022).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LineEnds {
    /// A line feed ends a line, and a CR before the end of the content belongs to the line ending.
    #[default]
    Text,
    /// C2-B-236: a snippet value keeps the CR at its end, and the blanks before it.
    Snippet,
    /// In a cell a line feed is a space, and the row goes on behind a CR.
    Cell,
}

/// What stands behind a place in its line: content, the line ending, or the one CR that the line ending takes.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Behind {
    #[default]
    Content,
    Line,
    Cr,
}

impl Behind {
    fn line_where(ends: bool) -> Self {
        if ends { Self::Line } else { Self::Content }
    }
}

/// What the start of the text `value`, with `behind` behind it, is for the text before it; `None` where it is empty.
pub(super) fn start_of_text(value: &str, behind: Behind, at: LineEnds) -> Option<Behind> {
    let is_last_cr = value == "\r" && behind == Behind::Line && at == LineEnds::Text;
    (!value.is_empty()).then(|| {
        if is_last_cr || (at != LineEnds::Cell && value.starts_with("\r\n")) {
            Behind::Cr
        } else {
            Behind::line_where(at != LineEnds::Cell && value.starts_with('\n'))
        }
    })
}

/// What the start of `content` is for the text before it, by `start_of` of each child with what stands behind that child.
pub(super) fn start_of_content<T>(
    content: &[T],
    behind: Behind,
    start_of: impl Fn(&T, Behind) -> Option<Behind>,
) -> Option<Behind> {
    content.iter().rev().fold(None, |start, child| {
        start_of(child, start.unwrap_or(behind)).or(start)
    })
}

/// C2-A-175: a ruby is written as its content, so it starts with its first `base`, in front of a parenthesis.
pub(super) fn start_of_ruby<T>(
    base: &[T],
    start_of: impl Fn(&T, Behind) -> Option<Behind>,
) -> Behind {
    start_of_content(base, Behind::Content, start_of).unwrap_or_default()
}

/// What the start of `node` is for the text before it, or `None` where it writes nothing.
fn start_of<J: JsonTree>(node: &J, behind: Behind, at: LineEnds) -> Option<Behind> {
    if let Some(slot) = unwritten_wrapper(node) {
        let content = node.field(slot).and_then(J::items).unwrap_or_default();
        return start_of_content(content, behind, |n, b| start_of(n, b, at));
    }
    let kind = kind(node);
    let writes_nothing = match kind {
        "soft_break" => return Some(Behind::Line),
        "text" => {
            let value = node.field("value").and_then(J::string).unwrap_or("");
            return start_of_text(value, behind, at);
        }
        "citation_group" => node
            .field("raw")
            .and_then(J::string)
            .unwrap_or("")
            .is_empty(),
        "ruby" => {
            let base = node
                .field("pairs")
                .and_then(J::items)?
                .first()?
                .field("base");
            let base = base.and_then(J::items).unwrap_or_default();
            return Some(start_of_ruby(base, |n, b| start_of(n, b, at)));
        }
        _ => holds_nothing(node),
    };
    (!writes_nothing).then_some(Behind::Content)
}

/// `inline::edges::holds_nothing` on either JSON form.
fn holds_nothing<J: JsonTree>(node: &J) -> bool {
    grammar::delimiter(NodeKind::from_name(kind(node))).is_some() && content_writes_nothing(node)
}

fn content_writes_nothing<J: JsonTree>(node: &J) -> bool {
    let slot = unwritten_wrapper(node).unwrap_or("children");
    let content = node.field(slot).and_then(J::items);
    content
        .unwrap_or_default()
        .iter()
        .all(|child| match kind(child) {
            "text" => (child.field("value").and_then(J::string)).is_none_or(str::is_empty),
            _ if unwritten_wrapper(child).is_some() => content_writes_nothing(child),
            _ => holds_nothing(child),
        })
}

/// Whether a text in the slot `parts` of `value` is a target. The other nodes there go on `open`.
fn has_path_target<'t, J: JsonTree>(
    value: &'t J,
    parts: &[String],
    line_end: Behind,
    open: &mut Open<'t, J>,
) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        if let Some(items) = value.items() {
            return has_list_target(items, line_end, open);
        }
        if value.field("type").is_some() && kind(value) != "text" {
            open.push((value, Behind::Content));
        }
        return false;
    };
    if first == "*" {
        if let Some(items) = value.items() {
            return items
                .iter()
                .any(|item| has_path_target(item, rest, line_end, open));
        }
        return value.entries().is_some_and(|mut entries| {
            entries.any(|(_, item)| has_path_target(item, rest, line_end, open))
        });
    }
    value
        .field(first)
        .is_some_and(|inner| has_path_target(inner, rest, line_end, open))
}

fn has_list_target<'t, J: JsonTree>(
    items: &'t [J],
    line_end: Behind,
    open: &mut Open<'t, J>,
) -> bool {
    let mut behind = line_end;
    items.iter().rev().any(|item| {
        if line_end_text(item, behind, LineEnds::Text).is_some() {
            return true;
        }
        if kind(item) != "text" {
            open.push((item, behind));
        }
        behind = start_of(item, behind, LineEnds::Text).unwrap_or(behind);
        false
    })
}

/// [`ty`] of either JSON form.
fn kind<J: JsonTree>(v: &J) -> &str {
    v.field("type").and_then(J::string).unwrap_or("")
}

fn ty(v: &Value) -> &str {
    crate::view::json_field(v, "type")
        .and_then(Value::as_str)
        .unwrap_or("")
}

struct Run<'a> {
    delimited: &'a dyn Fn(&Value, &str) -> bool,
    removed: HashMap<String, Vec<usize>>,
    cuts: HashMap<String, Vec<Cut>>,
    line_ends: LineEnds,
}

fn trim_node(node: &mut Value, at: &str, line_end: Behind, run: &mut Run<'_>) {
    let kind = ty(node).to_string();
    let slots = Slots::of(node, line_end);
    let above = run.line_ends;
    if kind == "snippet_definition" {
        run.line_ends = LineEnds::Snippet;
    }
    for path in slot_paths(NodeKind::from_name(&kind)) {
        if kind == "table" && matches!(path.as_slice(), [only] if only == "children") {
            trim_cells(node, path, at, run);
        } else {
            trim_path(node, path, at, slots.ends_line(path), run);
        }
    }
    run.line_ends = above;
}

/// A table that trimming would turn delimited keeps its cells as they are, as one that is
/// delimited already.
fn trim_cells(table: &mut Value, path: &[String], at: &str, run: &mut Run<'_>) {
    if (run.delimited)(table, at) {
        return;
    }
    let saved = table.get("children").cloned();
    let mut cells = Run {
        delimited: run.delimited,
        removed: HashMap::new(),
        // A line feed in a cell is a space, so no text of it is cut.
        cuts: HashMap::new(),
        line_ends: LineEnds::Cell,
    };
    trim_path(table, path, at, Behind::Content, &mut cells);
    if (run.delimited)(table, at) {
        if let (Some(saved), Some(map)) = (saved, table.as_object_mut()) {
            map.insert("children".into(), saved);
        }
        return;
    }
    run.removed.extend(cells.removed);
}

fn escaped(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn trim_path(v: &mut Value, parts: &[String], at: &str, line_end: Behind, run: &mut Run<'_>) {
    let Some((first, rest)) = parts.split_first() else {
        if v.is_array() {
            trim_list(v, at, line_end, run);
        } else if v.get("type").is_some() && NodeKind::from_name(ty(v)) != NodeKind::Text {
            trim_node(v, at, Behind::Content, run);
        }
        return;
    };
    if first != "*" {
        if let Some(inner) = v.get_mut(first.as_str()) {
            trim_path(
                inner,
                rest,
                &format!("{at}/{}", escaped(first)),
                line_end,
                run,
            );
        }
        return;
    }
    if let Some(items) = v.as_array_mut() {
        for (k, inner) in items.iter_mut().enumerate() {
            trim_path(inner, rest, &format!("{at}/{k}"), line_end, run);
        }
    } else if let Some(map) = v.as_object_mut() {
        for (k, inner) in map.iter_mut() {
            trim_path(inner, rest, &format!("{at}/{}", escaped(k)), line_end, run);
        }
    }
}

/// The text `item` without its line-end spaces and tabs, or `None` where it has none.
fn line_end_text<J: JsonTree>(item: &J, behind: Behind, at: LineEnds) -> Option<TrimmedText> {
    // The attribute block of a text follows it, so its spaces end no line; a field dropped with the node is a loss.
    if kind(item) != "text"
        || ["attrs", "data", "lang", "dir", "metadata"]
            .iter()
            .any(|f| item.field(f).is_some())
    {
        return None;
    }
    let value = item.field("value").and_then(J::string)?;
    trimmed_text(value, behind, at)
}

/// C2-W-151, C2-W-022: `value` without the spaces and tabs before its line feeds and, where its line ends `behind` it,
/// at its end, before the one CR that the line ending takes too; `None` where that changes nothing. The line feed or the CR itself stays a loss of
/// the text. A text node is removed only when trimming leaves nothing of it.
pub(super) fn trimmed_text(value: &str, behind: Behind, at: LineEnds) -> Option<TrimmedText> {
    let blanks = [' ', '\t'];
    let kept = if behind == Behind::Content {
        value
    } else {
        value.trim_end_matches(blanks)
    };
    let ends_in_cr = behind == Behind::Line && at == LineEnds::Text && spaced_cr(kept);
    if at == LineEnds::Cell || !(ends_in_cr || spaced_line(kept)) {
        return (kept.len() < value.len()).then(|| TrimmedText {
            value: kept.to_string(),
            cuts: Vec::new(),
        });
    }
    let mut cuts = Vec::new();
    let mut out = String::with_capacity(kept.len());
    let mut lines = kept.split('\n').peekable();
    while let Some(line) = lines.next() {
        let feed = if lines.peek().is_some() {
            "\n"
        } else if ends_in_cr {
            ""
        } else {
            out.push_str(line);
            break;
        };
        let (text, cr) = match line.strip_suffix('\r') {
            Some(text) => (text, "\r"),
            None => (line, ""),
        };
        let written = text.trim_end_matches(blanks);
        out.push_str(written);
        if written.len() < text.len() {
            cuts.push(Cut {
                at: out.len(),
                len: text.len() - written.len(),
            });
        }
        out.push_str(cr);
        out.push_str(feed);
    }
    Some(TrimmedText { value: out, cuts })
}

/// Right to left, so a text before a dropped text sees what follows it then.
fn trim_list(list: &mut Value, at: &str, line_end: Behind, run: &mut Run<'_>) {
    let Some(items) = list.as_array_mut() else {
        return;
    };
    let mut behind = line_end;
    for i in (0..items.len()).rev() {
        let Some(item) = items.get_mut(i) else {
            continue;
        };
        if NodeKind::from_name(ty(item)) != NodeKind::Text {
            trim_node(item, &format!("{at}/{i}"), behind, run);
            behind = start_of(&*item, behind, run.line_ends).unwrap_or(behind);
            continue;
        }
        if let Some(TrimmedText { value: kept, cuts }) =
            line_end_text(&*item, behind, run.line_ends)
        {
            if !cuts.is_empty() {
                run.cuts.insert(format!("{at}/{i}"), cuts);
            }
            if kept.is_empty() {
                items.remove(i);
                run.removed.entry(at.to_string()).or_default().push(i);
                continue;
            }
            if let Some(value) = item.get_mut("value") {
                *value = kept.into();
            }
        }
        behind = start_of(&*item, behind, run.line_ends).unwrap_or(behind);
    }
}

impl PathMap {
    /// The path in the supplied tree of a path of the copy, with the offset behind [`TEXT_AT`] in the supplied value.
    pub fn remap(&self, path: &str) -> String {
        let (path, at) = match path.split_once(TEXT_AT) {
            Some((path, at)) => (path, at.parse::<usize>().ok()),
            None => (path, None),
        };
        let path = self.remap_path(path);
        let Some(at) = at else {
            return path;
        };
        let cuts = path
            .strip_suffix("/value")
            .and_then(|text| self.cuts.get(text));
        let gone: usize = (cuts.into_iter().flatten())
            .take_while(|cut| cut.at <= at)
            .map(|cut| cut.len)
            .sum();
        format!("{path}{TEXT_AT}{}", at + gone)
    }

    fn remap_path(&self, path: &str) -> String {
        if self.kept.is_empty() {
            return path.to_string();
        }
        let mut out = String::with_capacity(path.len());
        for step in path.split('/').skip(1) {
            let index = step.parse::<usize>().ok();
            let orig = index.and_then(|k| self.kept.get(&out).and_then(|keep| keep.get(k)));
            out.push('/');
            if let Some(orig) = orig {
                out.push_str(&orig.to_string());
            } else {
                out.push_str(step);
            }
        }
        out
    }

    /// The path in the copy of a path of the supplied tree, or `None` inside a removed node.
    pub fn forward(&self, path: &str) -> Option<String> {
        if self.kept.is_empty() {
            return Some(path.to_string());
        }
        let mut supplied = String::with_capacity(path.len());
        let mut out = String::with_capacity(path.len());
        for step in path.split('/').skip(1) {
            let mapped = match (self.kept.get(&supplied), step.parse::<usize>()) {
                (Some(keep), Ok(k)) => Some(keep.binary_search(&k).ok()?),
                _ => None,
            };
            supplied.push('/');
            supplied.push_str(step);
            out.push('/');
            if let Some(at) = mapped {
                out.push_str(&at.to_string());
            } else {
                out.push_str(step);
            }
        }
        Some(out)
    }

    /// The sidecar entries with their paths in the copy; an entry or wrap of a removed node is gone.
    pub fn forward_layout(&self, layout: &[Entry]) -> Vec<Entry> {
        moved_layout(layout, |path| self.forward(path))
    }
}

/// The sidecar entries at the paths `forward` gives; an entry or wrap of a removed node is gone.
pub(super) fn moved_layout(
    layout: &[Entry],
    forward: impl Fn(&str) -> Option<String>,
) -> Vec<Entry> {
    layout
        .iter()
        .filter_map(|entry| {
            let mut entry = Entry {
                path: forward(&entry.path)?,
                ..entry.clone()
            };
            if let Some(wraps) = &mut entry.facts.wraps {
                wraps.retain_mut(|wrap| forward(&wrap.path).map(|path| wrap.path = path).is_some());
            }
            Some(entry)
        })
        .collect()
}

impl Trimmed {
    pub(super) fn into_parts(self) -> (Value, PathMap) {
        (self.doc, self.paths)
    }

    /// The path in the supplied tree of a path of the copy.
    pub fn remap(&self, path: &str) -> String {
        self.paths.remap(path)
    }

    /// The path in the copy of a path in the supplied tree.
    #[cfg(test)]
    pub fn forward(&self, path: &str) -> Option<String> {
        self.paths.forward(path)
    }

    /// The sidecar entries after path changes.
    pub fn forward_layout(&self, layout: &[Entry]) -> Vec<Entry> {
        self.paths.forward_layout(layout)
    }
}

#[cfg(test)]
mod tests {
    use super::trim;
    use serde_json::json;

    #[test]
    fn spaces_before_inline_children_do_not_copy_the_tree() {
        let doc = json!({ "type": "document", "children": [{ "type": "paragraph", "children": [
            { "type": "text", "value": "a " },
            { "type": "emphasis", "children": [{ "type": "text", "value": "b" }] }
        ] }] });
        assert!(trim(&doc, &|_, _| false).is_none());
    }

    #[test]
    fn paths_map_both_ways_around_a_removed_text() {
        let doc = json!({ "type": "document", "children": [{ "type": "paragraph", "children": [
            { "type": "text", "value": "a" }, { "type": "text", "value": " " },
            { "type": "soft_break" }, { "type": "text", "value": "b" }] }] });
        let trimmed = trim(&doc, &|_, _| false);
        assert!(trimmed.is_some(), "a trim");
        let Some(trimmed) = trimmed else { return };
        assert_eq!(
            trimmed.remap("/children/0/children/2"),
            "/children/0/children/3"
        );
        assert_eq!(
            trimmed.forward("/children/0/children/3").as_deref(),
            Some("/children/0/children/2")
        );
        assert_eq!(trimmed.forward("/children/0/children/1"), None);
        assert_eq!(
            trimmed.forward("/children/0").as_deref(),
            Some("/children/0")
        );
    }
}
