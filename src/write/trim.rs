//! C2-W-151: spaces and tabs that would end a source line in text are insignificant. The writer
//! writes a copy of a supplied tree without them, before a soft break and at the end of the content
//! of a line holder, and without the text nodes that hold nothing else; a loss path of the copy is
//! mapped back to the supplied tree. A wrapper that is not written does not count as something behind
//! the text (C2-W-022, carve#8641).

use super::TEXT_AT;
use super::facts::Entry;
use super::grammar;
use super::node::slot_paths;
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

/// The fields that an inline node writes behind its content.
const SUFFIXES: &[&str] = &["attrs", "lang"];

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
    let mut copy = doc.clone();
    let mut run = Run {
        delimited,
        removed: HashMap::new(),
        cuts: HashMap::new(),
        cell: false,
    };
    trim_node(&mut copy, "", false, &mut run);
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
        paths: PathMap { kept, cuts },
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

/// Whether `text` ends in a space or tab or holds one before a line feed.
pub(super) fn spaced(text: &str) -> bool {
    text.ends_with([' ', '\t']) || spaced_line(text)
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

/// Check the same line positions that `trim_list` can change before copying a tree.
pub(super) fn has_trim_target<J: JsonTree>(node: &J) -> bool {
    has_target(node, false)
}

/// [`has_trim_target`], where `line_end` tells whether a line ends behind `node`.
fn has_target<J: JsonTree>(node: &J, line_end: bool) -> bool {
    let kind = kind(node);
    let slots = Slots::of(node, line_end);
    slot_paths(NodeKind::from_name(kind))
        .iter()
        .any(|path| has_trim_target_path(node, path, slots.ends_line(path)))
}

/// Whether the line ends behind the content of each slot of a node.
#[derive(Clone, Copy)]
enum Slots {
    /// No slot, or only the children of a line holder.
    Block(bool),
    /// C2-A-175: the slot that a node without a spelling is written as.
    Transparent(&'static str, bool),
}

impl Slots {
    fn of<J: JsonTree>(node: &J, line_end: bool) -> Self {
        match unwritten_wrapper(node) {
            Some(slot) => Self::Transparent(slot, line_end),
            None => Self::Block(LINE_HOLDERS.contains(&kind(node))),
        }
    }

    fn ends_line(self, path: &[String]) -> bool {
        let [only] = path else {
            return false;
        };
        match self {
            Self::Block(holder) => holder && only == "children",
            Self::Transparent(slot, line_end) => line_end && only == slot,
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

/// Whether the text `value` starts with a line end, or `None` where it is empty. In a cell a line feed is a space.
pub(super) fn text_starts_with_line_end(value: &str, cell: bool) -> Option<bool> {
    let starts = || value.starts_with('\n') || value.starts_with("\r\n");
    (!value.is_empty()).then(|| !cell && starts())
}

/// Whether `node` starts with a line end, or `None` where it writes nothing.
fn starts_with_line_end<J: JsonTree>(node: &J, cell: bool) -> Option<bool> {
    if let Some(slot) = unwritten_wrapper(node) {
        let content = node.field(slot).and_then(J::items).unwrap_or_default();
        return content
            .iter()
            .find_map(|child| starts_with_line_end(child, cell));
    }
    let kind = kind(node);
    let writes_nothing = match kind {
        "soft_break" => return Some(true),
        "text" => {
            let value = node.field("value").and_then(J::string).unwrap_or("");
            return text_starts_with_line_end(value, cell);
        }
        "citation_group" => node
            .field("raw")
            .and_then(J::string)
            .unwrap_or("")
            .is_empty(),
        "ruby" => is_empty_list(node, "pairs"),
        _ => holds_nothing(node) && !SUFFIXES.iter().any(|field| node.field(field).is_some()),
    };
    (!writes_nothing).then_some(false)
}

/// `inline::edges::holds_nothing` on either JSON form.
fn holds_nothing<J: JsonTree>(node: &J) -> bool {
    grammar::delimiter(NodeKind::from_name(kind(node))).is_some() && content_writes_nothing(node)
}

fn content_writes_nothing<J: JsonTree>(node: &J) -> bool {
    let content = node.field("children").and_then(J::items);
    content
        .unwrap_or_default()
        .iter()
        .all(|child| match kind(child) {
            "text" => (child.field("value").and_then(J::string)).is_none_or(str::is_empty),
            "small_caps" => content_writes_nothing(child),
            _ => false,
        })
}

fn is_empty_list<J: JsonTree>(node: &J, field: &str) -> bool {
    node.field(field)
        .and_then(J::items)
        .is_none_or(<[J]>::is_empty)
}

fn has_trim_target_path<J: JsonTree>(value: &J, parts: &[String], line_end: bool) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        if let Some(items) = value.items() {
            return has_list_target(items, line_end);
        }
        return value.field("type").is_some() && kind(value) != "text" && has_trim_target(value);
    };
    if first == "*" {
        if let Some(items) = value.items() {
            return items
                .iter()
                .any(|item| has_trim_target_path(item, rest, line_end));
        }
        return value.entries().is_some_and(|mut entries| {
            entries.any(|(_, item)| has_trim_target_path(item, rest, line_end))
        });
    }
    value
        .field(first)
        .is_some_and(|inner| has_trim_target_path(inner, rest, line_end))
}

fn has_list_target<J: JsonTree>(items: &[J], line_end: bool) -> bool {
    let mut behind = line_end;
    items.iter().rev().any(|item| {
        if line_end_text(item, behind, false).is_some()
            || (kind(item) != "text" && has_target(item, behind))
        {
            return true;
        }
        behind = starts_with_line_end(item, false).unwrap_or(behind);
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
    /// The content stands in a table cell.
    cell: bool,
}

fn trim_node(node: &mut Value, at: &str, line_end: bool, run: &mut Run<'_>) {
    let kind = ty(node).to_string();
    let slots = Slots::of(node, line_end);
    for path in slot_paths(NodeKind::from_name(&kind)) {
        if kind == "table" && matches!(path.as_slice(), [only] if only == "children") {
            trim_cells(node, path, at, run);
        } else {
            trim_path(node, path, at, slots.ends_line(path), run);
        }
    }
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
        cell: true,
    };
    trim_path(table, path, at, false, &mut cells);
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

fn trim_path(v: &mut Value, parts: &[String], at: &str, line_end: bool, run: &mut Run<'_>) {
    let Some((first, rest)) = parts.split_first() else {
        if v.is_array() {
            trim_list(v, at, line_end, run);
        } else if v.get("type").is_some() && NodeKind::from_name(ty(v)) != NodeKind::Text {
            trim_node(v, at, false, run);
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
fn line_end_text<J: JsonTree>(item: &J, ends: bool, cell: bool) -> Option<TrimmedText> {
    // The attribute block of a text follows it, so its spaces end no line; a field dropped with the node is a loss.
    if kind(item) != "text"
        || ["attrs", "data", "lang", "dir", "metadata"]
            .iter()
            .any(|f| item.field(f).is_some())
    {
        return None;
    }
    let value = item.field("value").and_then(J::string)?;
    trimmed_text(value, ends, cell)
}

/// C2-W-151, C2-W-022: `value` without the spaces and tabs before its line feeds and, where a line `ends` behind it,
/// at its end; `None` where that changes nothing. The line feed itself stays a loss of the text. In a table cell it is
/// written as a space, so it ends no line. A text node is removed only when trimming leaves nothing of it.
pub(super) fn trimmed_text(value: &str, ends: bool, cell: bool) -> Option<TrimmedText> {
    let blanks = [' ', '\t'];
    let kept = if ends {
        value.trim_end_matches(blanks)
    } else {
        value
    };
    if cell || !spaced_line(kept) {
        return (kept.len() < value.len()).then(|| TrimmedText {
            value: kept.to_string(),
            cuts: Vec::new(),
        });
    }
    let mut cuts = Vec::new();
    let mut out = String::with_capacity(kept.len());
    let mut lines = kept.split('\n').peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_none() {
            out.push_str(line);
            break;
        }
        let (text, end) = match line.strip_suffix('\r') {
            Some(text) => (text, "\r\n"),
            None => (line, "\n"),
        };
        let written = text.trim_end_matches(blanks);
        out.push_str(written);
        if written.len() < text.len() {
            cuts.push(Cut {
                at: out.len(),
                len: text.len() - written.len(),
            });
        }
        out.push_str(end);
    }
    Some(TrimmedText { value: out, cuts })
}

/// Right to left, so a text before a dropped text sees what follows it then.
fn trim_list(list: &mut Value, at: &str, line_end: bool, run: &mut Run<'_>) {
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
            behind = starts_with_line_end(&*item, run.cell).unwrap_or(behind);
            continue;
        }
        if let Some(TrimmedText { value: kept, cuts }) = line_end_text(&*item, behind, run.cell) {
            if !cuts.is_empty() {
                run.cuts.insert(format!("{at}/{i}"), cuts);
            }
            if kept.is_empty() {
                items.remove(i);
                run.removed.entry(at.to_string()).or_default().push(i);
                continue;
            }
            if let Some(value) = item.get_mut("value") {
                *value = Value::String(kept);
            }
        }
        behind = starts_with_line_end(&*item, run.cell).unwrap_or(behind);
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
