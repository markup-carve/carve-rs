//! C2-W-117, C2-W-124: names the losses beside a verbatim span over a blank line at their own places. No source holds
//! such a span, and it keeps the read-back from being compared around it. The losses of the tree without these spans
//! do not follow from them.

use super::code_value::holds_blank_line;
use super::hidden_losses::is_marked;
use super::inline::is_inline_node;
use super::node::{for_each_slot, kind, pointer, result_fields, skipped_in, span, ty};
use super::taken_blocks::{BlockReadback, Readback, broken_spans, line_feeds, read_blocks};
use super::{Entry, for_each_owned_node_mut, in_document_order, loss_entry, parse_plain};
use crate::api::ByteRange;
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
use std::collections::{BTreeMap, HashMap, HashSet};

const STRUCTURE: &str = "structure-unspellable";

/// Puts a word in place of each math or literal span of `doc` over a blank line, and returns their line feeds by path.
pub(crate) fn replace_spans(doc: &mut Document) -> BTreeMap<String, usize> {
    let mut spans = BTreeMap::new();
    let mut skipped: Option<String> = None;
    for_each_owned_node_mut(doc, &mut |node, path| {
        if skipped.as_ref().is_some_and(|at| path.starts_with(at)) || path.contains("/metadata/") {
            return false;
        }
        skipped = None;
        let value = match node {
            Node::LiteralInline(n) => &mut n.value,
            Node::Math(n) => &mut n.value,
            // These write their source.
            Node::BlockExtension(_) | Node::InlineExtension(_) | Node::Include(_) => {
                skipped = Some(format!("{path}/"));
                return false;
            }
            _ => return false,
        };
        if holds_blank_line(value) {
            spans.insert(path.to_string(), line_feeds(value));
            *value = "x".into();
        }
        false
    });
    spans
}

/// A write of a tree: its source and its losses.
pub(crate) struct Written<'a> {
    pub(crate) source: &'a str,
    pub(crate) losses: Vec<Entry>,
}

/// The losses of `written`, with the blocks that a span takes in and those losses of `alone`, the write of `doc`, that
/// they do not cover. `written` wrote the tree `original`, which [`replace_spans`] made `doc` with `spans`.
pub(crate) fn merge(
    original: V<'_>,
    doc: V<'_>,
    spans: &BTreeMap<String, usize>,
    written: Written<'_>,
    alone: Written<'_>,
) -> Vec<Entry> {
    let (Some(readback), Some(control)) = (parse_plain(written.source), parse_plain(alone.source))
    else {
        return written.losses;
    };
    let readback = V::Json(&readback);
    let source = Readback {
        source: written.source,
        tree: readback,
    };
    let control = Readback {
        source: alone.source,
        tree: V::Json(&control),
    };
    let lost = structural(&alone.losses);
    let named: HashSet<_> = written.losses.iter().map(path_of).collect();
    let broken = broken_spans(original, &named);
    let blocks = read_blocks(original, &source, &control, spans, &lost, &named, &broken);
    let mut kept = with_taken_blocks(
        original,
        written.losses,
        &alone.losses,
        spans,
        &blocks,
        &broken,
    );
    let replaced = spans
        .keys()
        .filter_map(|path| Some(lost_node(pointer(doc, path)?, path)));
    add_uncovered(&mut kept, replaced.collect(), true);
    add_uncovered(&mut kept, unheld(original, readback, alone.losses), true);
    lose_marks_in_lines(&mut kept, doc, spans);
    in_document_order(doc, kept)
}

/// C2-A-069: adds the losses of the marks around each of `spans` in a line block, whose two ends stand in different lines.
/// A line block in a caption or a cell is written as its text.
fn lose_marks_in_lines(kept: &mut Vec<Entry>, doc: V<'_>, spans: &BTreeMap<String, usize>) {
    let mut named = structural(kept);
    let is_math = |path: &str| pointer(doc, path).is_some_and(|node| kind(node) == NodeKind::Math);
    // CC-8310: math is reported alone.
    for span in spans.keys().filter(|span| !is_math(span)) {
        let mut above = ancestors(span).filter_map(|path| Some((path, pointer(doc, path)?)));
        let mut marks = Vec::new();
        let host = above.find(|&(path, node)| {
            let is_inline = is_inline_node(kind(node));
            if is_inline && is_marked(node) {
                marks.push((path, node));
            }
            !is_inline && !matches!(kind(node), NodeKind::RubyPair | NodeKind::Unknown)
        });
        let is_flat = |(_, node): (&str, V<'_>)| {
            matches!(kind(node), NodeKind::Caption | NodeKind::TableCell)
        };
        if host.is_some_and(|(_, node)| kind(node) == NodeKind::Line) && !above.any(is_flat) {
            marks.retain(|(path, _)| named.insert((*path).to_string()));
            kept.extend(marks.into_iter().map(|(path, node)| lost_node(node, path)));
        }
    }
}

/// Adds the losses of the values in `node`, which is lost, that hold a line feed.
fn line_feed_losses(node: V<'_>, path: &str, losses: &mut Vec<Entry>) {
    if kind(node) == NodeKind::Text {
        let value = node.get("value");
        if value.is_some_and(|value| value.as_str().is_some_and(|value| value.contains('\n'))) {
            let message =
                "Carve source cannot spell the value field of a text node here".to_string();
            losses.push(loss_entry(
                "field-unspellable",
                message,
                format!("{path}/value"),
                range_of(node),
            ));
        }
        return;
    }
    for_each_slot(node, false, &mut |nodes, step, single| {
        if !super::hidden_losses::is_written_slot(node, step) {
            return;
        }
        for (at, child) in nodes.iter().enumerate() {
            let below = if single {
                format!("{path}/{step}")
            } else {
                format!("{path}/{step}/{at}")
            };
            line_feed_losses(child, &below, losses);
        }
    });
}

/// `entries` with the highest nodes that a span takes in. Below such a node the texts with a line feed and the
/// fields that `alone` loses are named too. A block that reads back has the losses it has in `alone`, and a node above a
/// span is not lost for the span.
fn with_taken_blocks(
    doc: V<'_>,
    mut entries: Vec<Entry>,
    alone: &[Entry],
    spans: &BTreeMap<String, usize>,
    blocks: &BlockReadback<'_>,
    broken: &BTreeMap<String, usize>,
) -> Vec<Entry> {
    let lost_alone: HashSet<_> = alone.iter().map(path_of).collect();
    let above_spans = paths_above(spans.keys().map(String::as_str));
    entries.retain(|entry| {
        let path = path_of(entry);
        let structural = entry.code == STRUCTURE;
        if !structural && entry.code != "field-unspellable" {
            return true;
        }
        let taken = |at: &str| blocks.taken.contains_key(at);
        if taken(path) || ancestors(path).any(taken) {
            return false;
        }
        let is_broken = |path: &str| broken.contains_key(path);
        if lost_alone.contains(path) || path.strip_suffix("/value").is_some_and(is_broken) {
            return true;
        }
        let held = std::iter::once(path)
            .chain(ancestors(path))
            .any(|at| blocks.held.contains(at));
        !(held || blocks.above.contains(path) || structural && above_spans.contains(path))
    });
    let mut lost = Vec::new();
    for (path, node) in &blocks.taken {
        lost.push(lost_node(*node, path));
        line_feed_losses(*node, path, &mut lost);
    }
    // A field that a lost node cannot spell is lost for a reason of its own, but a text goes with its block.
    let is_text = |path: &str| {
        let node = path.strip_suffix("/value").and_then(|at| pointer(doc, at));
        node.is_some_and(|node| kind(node) == NodeKind::Text)
    };
    let fields = alone.iter().filter(|entry| {
        let path = path_of(entry);
        entry.code == "field-unspellable"
            && !is_text(path)
            && ancestors(path).any(|at| blocks.taken.contains_key(at))
    });
    lost.extend(fields.cloned());
    add_uncovered(&mut entries, lost, false);
    entries
}

fn path_of(entry: &Entry) -> &str {
    entry.path.as_deref().unwrap_or("")
}

fn structural(entries: &[Entry]) -> HashSet<String> {
    let lost = entries.iter().filter(|entry| entry.code == STRUCTURE);
    lost.map(|entry| path_of(entry).to_string()).collect()
}

fn lost_node(node: V<'_>, path: &str) -> Entry {
    let message = format!("Carve source cannot spell a {} node here", ty(node));
    loss_entry(STRUCTURE, message, path.to_string(), range_of(node))
}

fn range_of(node: V<'_>) -> Option<ByteRange> {
    span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    })
}

/// The paths that `path` stands below, the nearest first.
pub(super) fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(path.rsplit_once('/').map(|(up, _)| up), |up| {
        up.rsplit_once('/').map(|(up, _)| up)
    })
}

fn paths_above<'a>(paths: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut above = HashSet::new();
    for path in paths {
        for up in ancestors(path) {
            if !above.insert(up.to_string()) {
                break;
            }
        }
    }
    above
}

/// Adds the entries of `added` that no entry of `kept` names or holds and, with `leaves`, that none stands below.
fn add_uncovered(kept: &mut Vec<Entry>, added: Vec<Entry>, leaves: bool) {
    if added.is_empty() {
        return;
    }
    let wrappers = structural(kept);
    let mut named = if leaves {
        paths_above(kept.iter().map(path_of))
    } else {
        HashSet::new()
    };
    named.extend(kept.iter().map(|entry| path_of(entry).to_string()));
    kept.extend(added.into_iter().filter(|entry| {
        let path = path_of(entry);
        !named.contains(path) && !ancestors(path).any(|up| wrappers.contains(up))
    }));
}

/// The blocks whose values tell whether the source holds them.
fn is_compared(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Table | NodeKind::Paragraph | NodeKind::Heading
    )
}

/// The entries of `alone` whose node the source does not hold. Other content in the place of a span can change what
/// its neighbors need.
fn unheld(doc: V<'_>, readback: V<'_>, alone: Vec<Entry>) -> Vec<Entry> {
    let node_of = |entry: &Entry| {
        let path = path_of(entry);
        let node = std::iter::once(path)
            .chain(ancestors(path))
            .filter(|at| !at.is_empty())
            .find_map(|at| pointer(doc, at).filter(|node| kind(*node) != NodeKind::Unknown));
        node.filter(|node| is_compared(*node) || is_inline_node(kind(*node)))
            .map(|node| (path.to_string(), node))
    };
    let nodes: Vec<_> = alone.iter().filter_map(node_of).collect();
    let missing = missing_nodes(doc, readback, &nodes);
    let nodes: HashSet<_> = nodes.into_iter().map(|(path, _)| path).collect();
    let mut unheld = alone;
    unheld.retain(|entry| !nodes.contains(path_of(entry)) || missing.contains(path_of(entry)));
    unheld
}

/// The paths of those `nodes` that the source gives less often than `doc` holds them.
fn missing_nodes(doc: V<'_>, readback: V<'_>, nodes: &[(String, V<'_>)]) -> HashSet<String> {
    let mut missing: HashMap<String, isize> = nodes
        .iter()
        .map(|(_, node)| (node_key(*node, false), 0))
        .collect();
    if missing.is_empty() {
        return HashSet::new();
    }
    let kinds: HashSet<&str> = nodes.iter().map(|(_, node)| ty(*node)).collect();
    count_nodes(doc, 1, &kinds, &mut missing);
    count_nodes(readback, -1, &kinds, &mut missing);
    let gone = nodes.iter().filter(|(_, node)| {
        let count = missing.get(&node_key(*node, false));
        count.is_some_and(|count| *count > 0)
    });
    gone.map(|(path, _)| path.clone()).collect()
}

/// Adds `by` to the count of each key in `missing` for every node of one of `kinds` in `root` with it.
fn count_nodes(
    root: V<'_>,
    by: isize,
    kinds: &HashSet<&str>,
    missing: &mut HashMap<String, isize>,
) {
    let mut found = Vec::new();
    super::node::descendants(root, &mut found);
    for node in found.into_iter().filter(|node| kinds.contains(ty(*node))) {
        if let Some(count) = missing.get_mut(&node_key(node, false)) {
            *count += by;
        }
    }
}

/// The fields of `node` that tree equality compares, for a count of equal nodes.
pub(super) fn node_key(node: V<'_>, as_read: bool) -> String {
    let mut key = String::new();
    push_key(node, as_read, &mut key);
    key
}

fn push_key(value: V<'_>, as_read: bool, key: &mut String) {
    if let Some(text) = value.as_str() {
        let text = if as_read {
            super::hidden_losses::read_value(text)
        } else {
            text.into()
        };
        key.push_str(&text.len().to_string());
        key.push(':');
        key.push_str(&text);
    } else if let Some(items) = value.as_array() {
        key.push('[');
        for item in items {
            push_key(item, as_read, key);
            key.push(',');
        }
        key.push(']');
    } else if value.is_object() {
        let fields = value.get("type").and_then(|_| result_fields(value));
        key.push('{');
        value.each(&mut |name, field| {
            if !field.is_null() && !skipped_in(value, fields, name, false) {
                key.push_str(name);
                key.push('=');
                push_key(field, as_read, key);
                key.push(';');
            }
        });
        key.push('}');
    } else {
        key.push_str(&value.to_string());
    }
}
