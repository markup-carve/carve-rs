//! C2-W-117, C2-W-124: names the losses beside a verbatim span over a blank line at their own places. No source holds
//! such a span, and it keeps the read-back from being compared around it. The losses of the tree without these spans
//! do not follow from them.

use super::inline::is_inline_node;
use super::node::{children, kind, pointer, span, text, ty};
use super::{Entry, for_each_owned_node_mut, in_document_order, loss_entry, parse_plain};
use crate::api::ByteRange;
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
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
/// cover. `doc` is the written tree after [`replace_spans`] gave `spans`.
pub(crate) fn merge(
    doc: V<'_>,
    spans: &BTreeSet<String>,
    source: &str,
    written: Vec<Entry>,
    alone: Vec<Entry>,
) -> Vec<Entry> {
    let Some(readback) = parse_plain(source) else {
        return written;
    };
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
    let gone = gone_blocks(doc, V::Json(&readback), &blocks);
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
    add_uncovered(&mut kept, alone, true);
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

/// Adds the compared blocks from `node` down that stand in no other one.
fn compared_blocks<'t>(node: V<'t>, path: String, blocks: &mut BTreeMap<String, V<'t>>) {
    if is_compared(node) {
        blocks.insert(path, node);
        return;
    }
    for (at, child) in children(node).iter().enumerate() {
        compared_blocks(child, format!("{path}/children/{at}"), blocks);
    }
}

/// The paths of those `blocks` that `readback` gives less often than `doc` holds them.
fn gone_blocks(doc: V<'_>, readback: V<'_>, blocks: &BTreeMap<String, V<'_>>) -> HashSet<String> {
    let mut missing: HashMap<String, isize> =
        blocks.values().map(|node| (block_key(*node), 0)).collect();
    if missing.is_empty() {
        return HashSet::new();
    }
    count_blocks(doc, 1, &mut missing);
    count_blocks(readback, -1, &mut missing);
    let is_gone = |node: V<'_>| {
        missing
            .get(&block_key(node))
            .is_some_and(|count| *count > 0)
    };
    let gone = blocks.iter().filter(|(_, node)| is_gone(**node));
    gone.map(|(path, _)| path.clone()).collect()
}

fn count_blocks(root: V<'_>, by: isize, missing: &mut HashMap<String, isize>) {
    let mut nodes = Vec::new();
    super::node::descendants(root, &mut nodes);
    for node in nodes.into_iter().filter(|node| is_compared(*node)) {
        if let Some(count) = missing.get_mut(&block_key(node)) {
            *count += by;
        }
    }
}

/// What a block reads back as: its kind and the values below it.
pub(super) fn block_key(node: V<'_>) -> String {
    let mut key = String::new();
    push_key(node, &mut key);
    key
}

fn push_key(node: V<'_>, key: &mut String) {
    let value = super::hidden_losses::read_value(text(node));
    key.push_str(ty(node));
    key.push_str(&value.len().to_string());
    key.push(':');
    key.push_str(&value);
    for child in children(node) {
        key.push('(');
        push_key(child, key);
        key.push(')');
    }
}
