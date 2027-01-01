//! C2-W-117: a section has no spelling, and an extension without a source form gives way to its fallback. The blocks in
//! them are written in their place. The writer writes a copy of the tree that holds the blocks there, so each one is read
//! back and escaped as outside of the lost block.

use super::independent_losses::{ancestors, lost_node};
use super::lost_attribute_lines::STRUCTURE;
use super::node::{is_inline_parent, kind, list, pointer};
use super::{extension, for_each_owned_list_mut, in_document_order};
use crate::api::{Entry, LayoutRecord, WriterMark};
use crate::ast::NodeKind;
use crate::ast::owned::{Children, Document, Node};
use crate::view::V;
use std::collections::{HashMap, HashSet};

/// The blocks of a tree that are lost and written as their content, and where the other blocks stand in its copy
/// without them.
pub(crate) struct UnwrappedBlocks<'t> {
    doc: V<'t>,
    /// The lost blocks, by their paths in the tree.
    lost: HashMap<String, V<'t>>,
    /// The lists that hold one, by their paths in the tree.
    lists: HashSet<String>,
    /// The paths in the copy of the other blocks of these lists, by those in the tree, and the other way around.
    moved: HashMap<String, String>,
    supplied: HashMap<String, String>,
}

/// The slot of `node` whose blocks are written as blocks where `node` is written.
fn block_slot(node: V<'_>) -> Option<&'static str> {
    match kind(node) {
        NodeKind::BlockExtension | NodeKind::Table | NodeKind::Include => None,
        _ if is_inline_parent(node) => None,
        _ => Some("children"),
    }
}

/// The slot that is written in the place of the lost block `node` at `path`, or `None` where `node` has a spelling. The
/// extensions at the paths `refused` do not read back from their source form.
fn slot_in_place(node: V<'_>, path: &str, refused: &HashSet<String>) -> Option<&'static str> {
    match kind(node) {
        NodeKind::Section => Some("children"),
        NodeKind::BlockExtension => {
            let source = node.get("source");
            let has_form = source.and_then(extension::source_spelling).is_some();
            (!has_form || refused.contains(path)).then_some("fallback")
        }
        _ => None,
    }
}

/// The blocks that are written where `node` is written, as `block_slot` names them.
fn owned_blocks(node: &Node) -> Option<&Children> {
    match node {
        Node::Admonition(node) => Some(&node.children),
        Node::BlockQuote(node) => Some(&node.children),
        Node::DefinitionDescription(node) => Some(&node.children),
        Node::DefinitionList(node) => Some(&node.children),
        Node::Directive(node) => Some(&node.children),
        Node::Div(node) => Some(&node.children),
        Node::Document(node) => Some(&node.children),
        Node::FigureGroup(node) => Some(&node.children),
        Node::Footnote(node) => Some(&node.children),
        Node::LineBlock(node) => Some(&node.children),
        Node::List(node) => Some(&node.children),
        Node::ListItem(node) => Some(&node.children),
        _ => None,
    }
}

/// Whether a section or an extension stands below `doc` where its blocks are written. Reads the tree without a copy,
/// since most trees hold neither.
pub(crate) fn may_unwrap(doc: &Document) -> bool {
    let mut pending = vec![&doc.children];
    while let Some(blocks) = pending.pop() {
        for node in blocks {
            if matches!(node, Node::Section(_) | Node::BlockExtension(_)) {
                return true;
            }
            pending.extend(owned_blocks(node));
        }
    }
    false
}

/// The nearest of `path` and what is above it that has a place in `places`, with the rest of the path behind that place.
fn placed(places: &HashMap<String, String>, path: &str) -> Option<String> {
    std::iter::once(path)
        .chain(ancestors(path))
        .find_map(|at| Some(format!("{}{}", places.get(at)?, path.get(at.len()..)?)))
}

/// A list that is walked, with its path.
type Open<'t> = (Vec<V<'t>>, usize, String);

fn open<'t>(node: V<'t>, slot: &str, path: &str) -> Open<'t> {
    (
        list(node, slot).into_iter().flatten().collect(),
        0,
        format!("{path}/{slot}"),
    )
}

impl<'t> UnwrappedBlocks<'t> {
    /// The lost blocks of `doc`, in which the extensions at the paths `refused` do not read back from their source form.
    pub(crate) fn of(doc: V<'t>, refused: &HashSet<String>) -> Self {
        let mut found = Self {
            doc,
            lost: HashMap::new(),
            lists: HashSet::new(),
            moved: HashMap::new(),
            supplied: HashMap::new(),
        };
        let mut pending = vec![(doc, String::new(), String::new())];
        while let Some((node, path, copy)) = pending.pop() {
            if let Some(slot) = block_slot(node) {
                let copy = format!("{copy}/{slot}");
                let blocks = found.blocks_in(open(node, slot, &path), refused);
                let is_changed = found.lists.contains(&blocks.path);
                for (at, (child, own)) in blocks.kept.into_iter().enumerate() {
                    let moved = format!("{copy}/{at}");
                    if is_changed {
                        found.moved.insert(own.clone(), moved.clone());
                        found.supplied.insert(moved.clone(), own.clone());
                    }
                    pending.push((child, own, moved));
                }
            }
        }
        found
    }

    /// The blocks that the copy of the list `outer` holds, with those of the lost blocks in it.
    fn blocks_in(&mut self, outer: Open<'t>, refused: &HashSet<String>) -> Blocks<'t> {
        let mut found = Blocks {
            path: outer.2.clone(),
            kept: Vec::with_capacity(outer.0.len()),
        };
        let mut lists = vec![outer];
        while let Some((nodes, at, path)) = lists.last_mut() {
            let Some(node) = nodes.get(*at).copied() else {
                lists.pop();
                continue;
            };
            let own = format!("{path}/{at}");
            *at += 1;
            if let Some(slot) = slot_in_place(node, &own, refused) {
                self.lists.insert(path.clone());
                self.lost.insert(own.clone(), node);
                lists.push(open(node, slot, &own));
            } else {
                found.kept.push((node, own));
            }
        }
        found
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lost.is_empty()
    }

    /// The number of lost blocks.
    pub(crate) fn len(&self) -> usize {
        self.lost.len()
    }

    /// Puts the content of the lost blocks in their place in `doc`.
    pub(crate) fn put_in_document(&self, doc: &mut Document) {
        // A list is visited behind the lists in it, so the paths are those of the tree.
        for_each_owned_list_mut(doc, &mut |nodes, path| {
            if !self.lists.contains(path) {
                return;
            }
            let mut unwrapped = Children::with_capacity(nodes.len());
            for (at, node) in std::mem::take(nodes).into_iter().enumerate() {
                if !self.lost.contains_key(&format!("{path}/{at}")) {
                    unwrapped.push(node);
                    continue;
                }
                match node {
                    Node::Section(mut section) => unwrapped.append(&mut section.children),
                    Node::BlockExtension(mut lost) => unwrapped.append(&mut lost.fallback),
                    node => unwrapped.push(node),
                }
            }
            *nodes = unwrapped;
        });
    }

    /// Moves the facts of a layout record to the copy. A lost block has no place there, and a path that names no node of
    /// the tree could name one of the copy.
    pub(crate) fn put_in_layout(&self, layout: &mut LayoutRecord) {
        let moved = |path: &mut String| {
            if let Some(moved) = placed(&self.moved, path) {
                *path = moved;
            }
        };
        let stays = |path: &str| pointer(self.doc, path).is_some() && !self.is_gone(path);
        layout.nodes.retain(|node| stays(&node.path));
        for node in &mut layout.nodes {
            moved(&mut node.path);
            if let Some(wraps) = &mut node.wraps {
                // C2-L-020: one that contradicts the tree drops all wraps of its cell.
                if !wraps.iter().all(|wrap| stays(&wrap.path)) {
                    wraps.clear();
                }
                for wrap in wraps {
                    moved(&mut wrap.path);
                }
            }
        }
    }

    /// Whether the copy holds nothing of what stands at `path`: a lost block, or a slot of one that is not written.
    fn is_gone(&self, path: &str) -> bool {
        let mut above = std::iter::once(path).chain(ancestors(path));
        let nearest = above.find(|at| self.lost.contains_key(*at) || self.moved.contains_key(*at));
        nearest.is_some_and(|at| self.lost.contains_key(at))
    }

    /// `entries`, the reports of the write of the copy, with their paths in the tree and with the lost blocks.
    pub(crate) fn with_losses(&self, mut entries: Vec<Entry>) -> Vec<Entry> {
        if self.is_empty() {
            return entries;
        }
        for path in entries.iter_mut().filter_map(|entry| entry.path.as_mut()) {
            if let Some(supplied) = placed(&self.supplied, path) {
                *path = supplied;
            }
        }
        let lost = self.lost.iter();
        entries.extend(lost.map(|(path, node)| lost_node(*node, path)));
        in_document_order(self.doc, entries)
    }
}

/// The blocks of the copy of a list, with their paths in the tree.
struct Blocks<'t> {
    /// The path of the list in the tree.
    path: String,
    kept: Vec<(V<'t>, String)>,
}

/// The paths of the extensions that gave way to their fallback, by the marks of their reports in `entries`.
pub(crate) fn refused_paths(entries: &[Entry]) -> impl Iterator<Item = String> + '_ {
    let refused = entries
        .iter()
        .filter(|entry| entry.mark == WriterMark::Fallback && entry.code == STRUCTURE);
    refused.filter_map(|entry| entry.path.clone())
}

/// `entries` without the marks that only the writer reads.
pub(crate) fn without_marks(mut entries: Vec<Entry>) -> Vec<Entry> {
    for entry in &mut entries {
        entry.mark = WriterMark::None;
    }
    entries
}
