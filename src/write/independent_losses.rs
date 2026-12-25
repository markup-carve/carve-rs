//! C2-W-117, C2-W-124: names the losses beside a verbatim span over a blank line at their own places. No source holds
//! such a span, and it keeps the read-back from being compared around it. The losses of the tree without these spans
//! do not follow from them.

use super::inline::is_inline_node;
use super::node::{children, kind, pointer, result_fields, skipped_in, span, ty};
use super::{Entry, for_each_owned_node_mut, in_document_order, loss_entry, parse_plain};
use crate::api::ByteRange;
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const STRUCTURE: &str = "structure-unspellable";

/// Puts a word in the place of each verbatim span of `doc` over a blank line and returns the paths of these spans.
pub(crate) fn replace_spans(doc: &mut Document) -> BTreeSet<String> {
    let mut spans = BTreeSet::new();
    let mut skipped: Option<String> = None;
    for_each_owned_node_mut(doc, &mut |node, path| {
        if skipped.as_ref().is_some_and(|at| path.starts_with(at)) || path.contains("/metadata/") {
            return false;
        }
        skipped = None;
        let value = match node {
            Node::Code(n) => &mut n.value,
            Node::LiteralInline(n) => &mut n.value,
            Node::Math(n) => &mut n.value,
            // These write their source, and a line of a line block has rules of its own (C2-A-069).
            Node::BlockExtension(_)
            | Node::InlineExtension(_)
            | Node::Include(_)
            | Node::Line(_) => {
                skipped = Some(format!("{path}/"));
                return false;
            }
            _ => return false,
        };
        if holds_blank_line(value) {
            *value = "x".into();
            spans.insert(path.to_string());
        }
        false
    });
    spans
}

fn holds_blank_line(value: &str) -> bool {
    let inner = value
        .split_once('\n')
        .and_then(|(_, rest)| rest.rsplit_once('\n'));
    inner.is_some_and(|(inner, _)| {
        inner.split('\n').any(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            line.trim_matches([' ', '\t']).is_empty()
        })
    })
}

/// The losses `written` of the write that gave `source`, with those in `alone`, the losses of `doc`, that they do not
/// cover. `doc` is the written tree `original` after [`replace_spans`] gave `spans`.
pub(crate) fn merge(
    original: V<'_>,
    doc: V<'_>,
    spans: &BTreeSet<String>,
    source: &str,
    written: Vec<Entry>,
    alone: Vec<Entry>,
) -> Vec<Entry> {
    let above = paths_above(spans.iter().map(String::as_str));
    let lost_alone = structural(&alone);
    let mut follows = HashSet::new();
    let mut blocks = BTreeMap::new();
    for path in structural(&written).difference(&lost_alone) {
        // A mark around such a span is lost with it, since the blank line ends its paragraph.
        if let Some(node) = pointer(doc, path).filter(|node| !is_inline_node(kind(*node))) {
            compared_blocks(node, path.clone(), &mut blocks);
            follows.insert(path.clone());
        }
    }
    blocks.retain(|path, _| !above.contains(path));
    let mut readback = Readback { source, tree: None };
    let gone = missing_nodes(original, &mut readback, &blocks, true);
    let mut kept = written;
    kept.retain(|entry| {
        let path = path_of(entry);
        entry.code != STRUCTURE
            || !follows.contains(path)
            || !above.contains(path) && (!blocks.contains_key(path) || gone.contains(path))
    });
    // A span can take the blocks behind it in. Such a block is lost beside each changed value in it.
    let taken = gone
        .iter()
        .filter_map(|path| Some(lost_node(*blocks.get(path)?, path)));
    add_uncovered(&mut kept, taken.collect(), false);
    let replaced = spans
        .iter()
        .filter_map(|path| Some(lost_node(pointer(doc, path)?, path)));
    add_uncovered(&mut kept, replaced.collect(), true);
    add_uncovered(&mut kept, unheld(original, &mut readback, alone), true);
    in_document_order(doc, kept)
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
    let range = span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    });
    loss_entry(STRUCTURE, message, path.to_string(), range)
}

/// The paths that `path` stands below, the nearest first.
fn ancestors(path: &str) -> impl Iterator<Item = &str> {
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

/// Adds the blocks from `node` down that hold no other block.
fn compared_blocks<'t>(node: V<'t>, path: String, blocks: &mut BTreeMap<String, V<'t>>) {
    if is_compared(node) || children(node).is_empty() {
        blocks.insert(path, node);
        return;
    }
    for (at, child) in children(node).iter().enumerate() {
        compared_blocks(child, format!("{path}/children/{at}"), blocks);
    }
}

/// The written source, read only where there is a node to look for.
struct Readback<'s> {
    source: &'s str,
    tree: Option<Value>,
}

impl Readback<'_> {
    fn tree(&mut self) -> Option<V<'_>> {
        if self.tree.is_none() {
            self.tree = parse_plain(self.source);
        }
        self.tree.as_ref().map(V::Json)
    }
}

/// The entries of `alone` whose node the source does not hold. Other content in the place of a span can change what
/// its neighbors need.
fn unheld(doc: V<'_>, readback: &mut Readback<'_>, alone: Vec<Entry>) -> Vec<Entry> {
    let node_of = |entry: &Entry| {
        let path = path_of(entry);
        let node = std::iter::once(path)
            .chain(ancestors(path))
            .filter(|at| !at.is_empty())
            .find_map(|at| pointer(doc, at).filter(|node| kind(*node) != NodeKind::Unknown));
        node.filter(|node| is_compared(*node) || is_inline_node(kind(*node)))
            .map(|node| (path.to_string(), node))
    };
    let nodes: BTreeMap<_, _> = alone.iter().filter_map(node_of).collect();
    let missing = missing_nodes(doc, readback, &nodes, false);
    let mut unheld = alone;
    unheld.retain(|entry| !nodes.contains_key(path_of(entry)) || missing.contains(path_of(entry)));
    unheld
}

/// The paths of those `nodes` that the source gives less often than `doc` holds them. With `as_read`, a value of `doc`
/// counts as what it reads back as.
fn missing_nodes(
    doc: V<'_>,
    readback: &mut Readback<'_>,
    nodes: &BTreeMap<String, V<'_>>,
    as_read: bool,
) -> HashSet<String> {
    let mut missing: HashMap<String, isize> = nodes
        .values()
        .map(|node| (node_key(*node, as_read), 0))
        .collect();
    if missing.is_empty() {
        return HashSet::new();
    }
    let kinds: HashSet<&str> = nodes.values().map(|node| ty(*node)).collect();
    count_nodes(doc, 1, as_read, &kinds, &mut missing);
    if let Some(tree) = readback.tree() {
        count_nodes(tree, -1, false, &kinds, &mut missing);
    }
    let gone = nodes.iter().filter(|(_, node)| {
        let count = missing.get(&node_key(**node, as_read));
        count.is_some_and(|count| *count > 0)
    });
    gone.map(|(path, _)| path.clone()).collect()
}

/// Adds `by` to the count of each key in `missing` for every node of one of `kinds` in `root` with it.
fn count_nodes(
    root: V<'_>,
    by: isize,
    as_read: bool,
    kinds: &HashSet<&str>,
    missing: &mut HashMap<String, isize>,
) {
    let mut found = Vec::new();
    super::node::descendants(root, &mut found);
    for node in found.into_iter().filter(|node| kinds.contains(ty(*node))) {
        if let Some(count) = missing.get_mut(&node_key(node, as_read)) {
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
