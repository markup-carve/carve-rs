//! C2-W-057: an item, a description or a term without content is written as its marker and an empty line comment. The
//! comment stands in for the content before the write, so the read-back compares the list around it as it is written. The
//! blank blocks that open any other body are taken out before the write, so its first content takes the place behind the
//! marker (C2-W-117).

use super::flatten::may_hold_break;
use super::lead_cuts::LeadCuts;
use super::line_block_comments::written_lists;
use super::located::{in_document_order, loss_entry};
use super::node::{caption, children, kind, list, pointer, s, span, text, ty};
use super::trim::moved_layout;
use super::unhosted_fields::losses_below;
use super::{Settings, Value, facts, for_each_owned_node_mut, inline};
use crate::api::{ByteRange, Entry};
use crate::ast::owned::{Children, Comment, Document, Node};
use crate::ast::{CommentForm, NodeKind};
use crate::view::{Arr, V};
use std::borrow::Cow;
use std::collections::HashSet;

/// The bodies of a tree without content, by path, and the blank blocks that open the others.
#[derive(Default)]
pub(crate) struct EmptyBodies {
    hosts: HashSet<String>,
    cuts: LeadCuts,
    /// The losses of the bodies, of the blocks that are taken out, and of what they held.
    losses: Vec<Entry>,
    /// The extensions that are written as their fallback, although they have a source.
    refused: HashSet<String>,
}

/// Whether `node` is an item, a description or a term that is left with no content, or that blank blocks open.
pub(super) fn is_blank_body(node: V<'_>) -> bool {
    let bodies = EmptyBodies::default();
    bodies.is_empty(node, "") || !bodies.leads(node, "").is_empty()
}

/// The first `count` blocks of `nodes`, which stand at the path `slot`.
struct Lead<'t> {
    nodes: Arr<'t>,
    slot: String,
    count: usize,
}

fn is_qualified(node: V<'_>) -> bool {
    kind(node) == NodeKind::BlockExtension || s(node, "name").is_some_and(|n| n.contains('.'))
}

/// The fallback of an extension, with the step to it.
fn fallback(node: V<'_>) -> (Arr<'_>, &'static str) {
    list(node, "fallback").map_or_else(|| (children(node), "children"), |own| (own, "fallback"))
}

/// Whether the loss of the paragraph `node` is that of its breaks and pairs, and not its own (C2-W-124).
fn loses_content(node: V<'_>) -> bool {
    let mut is_plain = true;
    node.each(&mut |key, _| {
        is_plain = is_plain && matches!(key, "type" | "children" | "pos" | "id");
    });
    let is_text = |child: &V<'_>| kind(*child) == NodeKind::Text;
    let is_blank = |child: V<'_>| text(child).trim_matches([' ', '\t']).is_empty();
    is_plain
        && children(node).iter().any(|child| !is_text(&child))
        && children(node).iter().filter(is_text).all(is_blank)
}

/// Which of the blank inline nodes in a list are lost, each with what it holds.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// Each but the texts.
    All,
    /// Those of small caps, whose loss names the breaks in them.
    Caps,
    Extensions,
}

/// Calls `lost` with each lost node of the blank inline `nodes` at `slot` and its path.
fn for_each_held(nodes: Arr<'_>, slot: &str, which: Held, lost: &mut dyn FnMut(V<'_>, String)) {
    for (at, node) in nodes.iter().enumerate() {
        let path = format!("{slot}/{at}");
        let kind = kind(node);
        let is_named = match kind {
            NodeKind::InlineExtension => true,
            NodeKind::Text => false,
            NodeKind::SoftBreak => which == Held::All,
            _ => which != Held::Extensions,
        };
        if is_named {
            lost(node, path.clone());
        }
        if kind == NodeKind::InlineExtension {
            let (own, step) = fallback(node);
            for_each_held(own, &format!("{path}/{step}"), Held::All, lost);
        } else if kind == NodeKind::SmallCaps {
            let which = if which == Held::All {
                Held::Caps
            } else {
                which
            };
            for_each_held(children(node), &format!("{path}/children"), which, lost);
        }
    }
}

impl EmptyBodies {
    /// The empty bodies of `doc`, in which the extensions at the paths `refused` leave their source.
    fn of(doc: V<'_>, refused: HashSet<String>) -> Self {
        let mut found = Self {
            refused,
            ..Self::default()
        };
        let mut held = HashSet::new();
        found.visit(doc, "", &mut held);
        if found.fills() {
            held.extend(found.losses.iter().filter_map(|loss| loss.path.clone()));
            let mut unwritten = found.cuts.removed();
            unwritten.extend(found.hosts.iter().cloned());
            let fields = losses_below(doc, &unwritten, &held);
            found.losses.extend(fields);
        }
        found
    }

    fn drops_source(&self, node: V<'_>, path: &str) -> bool {
        node.get("source").is_none() || self.refused.contains(path)
    }

    fn is_empty(&self, node: V<'_>, path: &str) -> bool {
        let slot = || format!("{path}/children");
        match kind(node) {
            NodeKind::DefinitionTerm => self.are_blank(children(node), &slot),
            NodeKind::ListItem | NodeKind::DefinitionDescription => {
                self.are_bare(children(node), &slot)
            }
            _ => false,
        }
    }

    /// Whether each of the blocks at `slot` writes nothing.
    fn are_bare(&self, blocks: Arr<'_>, slot: &dyn Fn() -> String) -> bool {
        (blocks.iter().enumerate())
            .all(|(at, block)| self.is_bare(block, &|| format!("{}/{at}", slot())))
    }

    /// Whether the block at `path` writes nothing.
    fn is_bare(&self, block: V<'_>, path: &dyn Fn() -> String) -> bool {
        let inner = || format!("{}/children", path());
        match kind(block) {
            NodeKind::Paragraph => {
                caption(block).is_none() && self.are_blank(children(block), &inner)
            }
            NodeKind::Heading => self.are_blank(children(block), &inner),
            NodeKind::List | NodeKind::DefinitionList => children(block).is_empty(),
            NodeKind::Section => self.are_bare(children(block), &inner),
            NodeKind::BlockExtension => self.is_blank_extension(block, &path()),
            _ => false,
        }
    }

    /// The bare blocks before the first content of the item or description `node`, also those in a section or an
    /// extension that gives that content. None where the body is empty.
    fn leads<'t>(&self, node: V<'t>, path: &str) -> Vec<Lead<'t>> {
        let mut leads = Vec::new();
        if !matches!(
            kind(node),
            NodeKind::ListItem | NodeKind::DefinitionDescription
        ) {
            return leads;
        }
        let (mut nodes, mut slot) = (children(node), format!("{path}/children"));
        loop {
            let first = (nodes.iter().enumerate())
                .find(|(at, block)| !self.is_bare(*block, &|| format!("{slot}/{at}")));
            let Some((count, first)) = first else {
                return Vec::new();
            };
            let path = format!("{slot}/{count}");
            if count > 0 {
                leads.push(Lead { nodes, slot, count });
            }
            let (own, step) = match kind(first) {
                NodeKind::Section => (children(first), "children"),
                NodeKind::BlockExtension if self.drops_source(first, &path) => fallback(first),
                _ => break,
            };
            (nodes, slot) = (own, format!("{path}/{step}"));
        }
        leads
    }

    /// Whether each of the inline nodes at `slot` leaves its line empty.
    fn are_blank(&self, nodes: Arr<'_>, slot: &dyn Fn() -> String) -> bool {
        nodes.iter().enumerate().all(|(at, node)| {
            let path = || format!("{}/{at}", slot());
            match kind(node) {
                NodeKind::Text => text(node).trim_matches([' ', '\t', '\n']).is_empty(),
                NodeKind::SoftBreak => true,
                NodeKind::SmallCaps => {
                    self.are_blank(children(node), &|| format!("{}/children", path()))
                }
                NodeKind::InlineExtension => self.is_blank_extension(node, &path()),
                _ => inline::holds_nothing(node),
            }
        })
    }

    fn is_blank_extension(&self, node: V<'_>, path: &str) -> bool {
        if !is_qualified(node) || !self.drops_source(node, path) {
            return false;
        }
        let (own, step) = fallback(node);
        let slot = || format!("{path}/{step}");
        if kind(node) == NodeKind::BlockExtension {
            self.are_bare(own, &slot)
        } else {
            self.are_blank(own, &slot)
        }
    }

    /// Finds the blank bodies below `node`, and in `held` the paths of the extensions that the loss of a term covers.
    fn visit(&mut self, node: V<'_>, path: &str, held: &mut HashSet<String>) {
        if self.is_empty(node, path) {
            self.hosts.insert(path.to_string());
            self.lose(node, path.to_string());
            let slot = format!("{path}/children");
            if kind(node) == NodeKind::DefinitionTerm {
                let mut lost = |_: V<'_>, path: String| {
                    held.insert(path);
                };
                for_each_held(children(node), &slot, Held::All, &mut lost);
            } else {
                self.lose_blocks(children(node).iter(), &slot, true);
            }
            return;
        }
        for Lead { nodes, slot, count } in self.leads(node, path) {
            self.lose_blocks(nodes.iter().take(count), &slot, false);
            self.cuts.add(slot, count);
        }
        for (nodes, step) in written_lists(node, || self.refused.contains(path)) {
            for (at, child) in nodes.iter().enumerate() {
                self.visit(child, &format!("{path}/{step}/{at}"), held);
            }
        }
    }

    /// Loses the bare `blocks` at `slot`. In an empty body the loss of the body covers that of a paragraph.
    fn lose_blocks<'t>(
        &mut self,
        blocks: impl Iterator<Item = V<'t>>,
        slot: &str,
        in_empty_body: bool,
    ) {
        for (at, block) in blocks.enumerate() {
            let path = format!("{slot}/{at}");
            let loses_inline = kind(block) == NodeKind::Paragraph && loses_content(block);
            if !loses_inline || !in_empty_body {
                self.lose(block, path.clone());
            }
            match kind(block) {
                NodeKind::Paragraph | NodeKind::Heading => {
                    let which = if loses_inline {
                        Held::All
                    } else {
                        Held::Extensions
                    };
                    let slot = format!("{path}/children");
                    let mut lost = |node: V<'_>, path: String| self.lose(node, path);
                    for_each_held(children(block), &slot, which, &mut lost);
                }
                NodeKind::BlockExtension | NodeKind::Section => {
                    let (own, step) = fallback(block);
                    self.lose_blocks(own.iter(), &format!("{path}/{step}"), in_empty_body);
                }
                _ => {}
            }
        }
    }

    fn lose(&mut self, node: V<'_>, path: String) {
        let range = span(node).map(|(start_offset, end_offset)| ByteRange {
            start_offset,
            end_offset,
        });
        let message = format!("Carve source cannot spell a {} node here", ty(node));
        let entry = loss_entry("structure-unspellable", message, path, range);
        self.losses.push(entry);
    }

    /// Makes the supplied tree `doc` the copy.
    pub(super) fn fill_json(&self, doc: &mut Value) {
        for path in &self.refused {
            let node = doc.pointer_mut(path);
            if let Some(node) = node.and_then(|node| node.as_object_mut()) {
                node.remove("source");
            }
        }
        for path in &self.hosts {
            if let Some(slot) = doc.pointer_mut(&format!("{path}/children")) {
                *slot = serde_json::json!([{"type": "comment", "form": "line", "value": ""}]);
            }
        }
        for (slot, count) in self.cuts.innermost_first() {
            if let Some(nodes) = doc.pointer_mut(slot).and_then(|nodes| nodes.as_array_mut()) {
                nodes.drain(..count.min(nodes.len()));
            }
        }
    }

    /// [`EmptyBodies::fill_json`] of the owned tree.
    pub(crate) fn fill(&self, doc: &mut Document) {
        let comment = || {
            let mut own = Children::new();
            own.push(Node::Comment(Box::new(Comment {
                form: CommentForm::Line,
                ..Comment::default()
            })));
            own
        };
        for_each_owned_node_mut(doc, &mut |node, path| {
            // The lists above are cut already.
            let path = self.cuts.supplied_path(path).into_owned();
            let path = path.as_str();
            self.cut_owned(node, path);
            match node {
                Node::BlockExtension(n) if self.refused.contains(path) => n.source = None,
                Node::InlineExtension(n) if self.refused.contains(path) => n.source = None,
                Node::ListItem(n) if self.hosts.contains(path) => n.children = comment(),
                Node::DefinitionTerm(n) if self.hosts.contains(path) => n.children = comment(),
                Node::DefinitionDescription(n) if self.hosts.contains(path) => {
                    n.children = comment();
                }
                _ => {}
            }
            false
        });
    }

    /// Takes the blank blocks that open the slot of `node`, which stands at `path` in the supplied tree, out of it.
    fn cut_owned(&self, node: &mut Node, path: &str) {
        let (own, step) = match node {
            Node::ListItem(n) => (&mut n.children, "children"),
            Node::DefinitionDescription(n) => (&mut n.children, "children"),
            Node::Section(n) => (&mut n.children, "children"),
            Node::BlockExtension(n) => (&mut n.fallback, "fallback"),
            _ => return,
        };
        let count = self.cuts.count(&format!("{path}/{step}"));
        if count > 0 {
            *own = std::mem::take(own).into_iter().skip(count).collect();
        }
    }

    /// The path in the copy of a path in the supplied tree, or `None` for a node that is not in the copy.
    pub(crate) fn forward(&self, path: &str) -> Option<String> {
        let mut above = (path.match_indices('/')).filter_map(|(at, _)| path.get(..at));
        let is_gone = above.any(|above| self.hosts.contains(above));
        (!is_gone).then(|| self.cuts.written_path(path)).flatten()
    }

    /// `settings` with the layout of the nodes that the copy holds.
    pub(crate) fn moved_settings(&self, settings: &Settings) -> Settings {
        let moved = |layout: &Vec<facts::Entry>| moved_layout(layout, |path| self.forward(path));
        Settings {
            layout: settings.layout.as_ref().map(moved),
            ..settings.clone()
        }
    }

    /// The losses `entries` of the copy, at the paths of the tree `doc`, with those of the blank content in place of any
    /// at it or at a comment, which `doc` does not have.
    fn with_losses(&self, doc: V<'_>, mut entries: Vec<Entry>) -> Vec<Entry> {
        if !self.fills() {
            return entries;
        }
        let lost: HashSet<_> = self.losses.iter().filter_map(|e| e.path.clone()).collect();
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            let node = path.strip_suffix("/value").unwrap_or(path);
            let host = node.strip_suffix("/children/0");
            let is_comment = host.is_some_and(|host| self.hosts.contains(host));
            !(is_comment || entry.code == "structure-unspellable" && lost.contains(path))
        });
        entries.extend(self.losses.iter().cloned());
        in_document_order(doc, entries)
    }

    fn changes(&self) -> bool {
        self.fills() || !self.refused.is_empty()
    }

    /// Whether the copy has a comment more or a block less.
    fn fills(&self) -> bool {
        !self.hosts.is_empty() || !self.cuts.is_empty()
    }

    /// Whether each blank body is one of `other`.
    fn is_within(&self, other: &Self) -> bool {
        self.hosts.is_subset(&other.hosts) && self.cuts.removed().is_subset(&other.cuts.removed())
    }
}

/// Whether an extension with a source stands at `path`.
fn has_source(doc: V<'_>, path: &str) -> bool {
    pointer(doc, path).is_some_and(|node| {
        let kind = kind(node);
        (kind == NodeKind::InlineExtension || kind == NodeKind::BlockExtension)
            && is_qualified(node)
            && node.get("source").is_some()
    })
}

/// Writes the tree `doc` with `write`, which gets the bodies that take a comment. The fallback of a source that does not
/// read back (C2-X-023) may leave a body empty or with a blank start or hold such a body, so the tree is then written again.
/// With `limited`, the breaks of such a fallback may take its row past the limit of C2-L-035, with the same effect.
pub(crate) fn with_filled_bodies<S>(
    doc: V<'_>,
    limited: bool,
    mut write: impl FnMut(Option<&EmptyBodies>) -> (S, Vec<Entry>),
) -> (S, Vec<Entry>) {
    let mut bodies = EmptyBodies::of(doc, HashSet::new());
    // The copy has no source at a refused path, so the write of it need not report the extension.
    let mut given_way = Vec::new();
    loop {
        let (source, mut entries) = write(bodies.changes().then_some(&bodies));
        for path in entries.iter_mut().filter_map(|entry| entry.path.as_mut()) {
            if let Cow::Owned(supplied) = bodies.cuts.supplied_path(path) {
                *path = supplied;
            }
        }
        let mut refused = bodies.refused.clone();
        // A lost item shifts the comparison, so the loss of an extension behind it is no proof without the mark.
        for entry in entries.iter_mut().filter(|entry| entry.holds_fallback) {
            entry.holds_fallback = false;
            if let Some(path) = entry.path.clone().filter(|path| has_source(doc, path)) {
                refused.insert(path);
                given_way.push(entry.clone());
            }
        }
        if refused.len() > bodies.refused.len() {
            let breaks = limited
                && (refused.difference(&bodies.refused))
                    .filter_map(|path| pointer(doc, path))
                    .any(|node| may_hold_break(fallback(node).0));
            let next = EmptyBodies::of(doc, refused);
            if breaks || !next.is_within(&bodies) {
                bodies = next;
                continue;
            }
        }
        let known: HashSet<_> = entries.iter().map(|entry| entry.path.clone()).collect();
        given_way.retain(|entry| !known.contains(&entry.path));
        entries.append(&mut given_way);
        return (source, bodies.with_losses(doc, entries));
    }
}
