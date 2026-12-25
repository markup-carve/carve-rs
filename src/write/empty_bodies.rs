//! C2-W-057: an item, a description or a term without content is written as its marker and an empty line comment. The
//! comment stands in for the content before the write, so the read-back compares the list around it as it is written.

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
use std::collections::HashSet;

/// The bodies of a tree without content, by path.
#[derive(Default)]
pub(crate) struct EmptyBodies {
    hosts: HashSet<String>,
    /// The losses of the bodies and of what they held.
    losses: Vec<Entry>,
    /// The extensions that are written as their fallback, although they have a source.
    refused: HashSet<String>,
}

/// Whether `node` is an item, a description or a term that is left with no content.
pub(super) fn is_empty_body(node: V<'_>) -> bool {
    EmptyBodies::default().is_empty(node, "")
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
        if !found.hosts.is_empty() {
            held.extend(found.losses.iter().filter_map(|loss| loss.path.clone()));
            let fields = losses_below(doc, &found.hosts, &held);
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
        blocks.iter().enumerate().all(|(at, block)| {
            let path = || format!("{}/{at}", slot());
            let inner = || format!("{}/children", path());
            match kind(block) {
                NodeKind::Paragraph => {
                    caption(block).is_none() && self.are_blank(children(block), &inner)
                }
                NodeKind::Heading => self.are_blank(children(block), &inner),
                NodeKind::List | NodeKind::DefinitionList => children(block).is_empty(),
                NodeKind::BlockExtension => self.is_blank_extension(block, &path()),
                _ => false,
            }
        })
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

    /// Finds the empty bodies below `node`, and in `held` the paths of the extensions that the loss of a term covers.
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
                self.lose_blocks(children(node), &slot);
            }
            return;
        }
        for (nodes, step) in written_lists(node, || self.refused.contains(path)) {
            for (at, child) in nodes.iter().enumerate() {
                self.visit(child, &format!("{path}/{step}/{at}"), held);
            }
        }
    }

    fn lose_blocks(&mut self, blocks: Arr<'_>, slot: &str) {
        for (at, block) in blocks.iter().enumerate() {
            let path = format!("{slot}/{at}");
            let named_by_content = kind(block) == NodeKind::Paragraph && loses_content(block);
            if !named_by_content {
                self.lose(block, path.clone());
            }
            match kind(block) {
                NodeKind::Paragraph | NodeKind::Heading => {
                    let which = if named_by_content {
                        Held::All
                    } else {
                        Held::Extensions
                    };
                    let slot = format!("{path}/children");
                    let mut lost = |node: V<'_>, path: String| self.lose(node, path);
                    for_each_held(children(block), &slot, which, &mut lost);
                }
                NodeKind::BlockExtension => {
                    let (own, step) = fallback(block);
                    self.lose_blocks(own, &format!("{path}/{step}"));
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
            if let Some(node) = doc.pointer_mut(path).and_then(Value::as_object_mut) {
                node.remove("source");
            }
        }
        for path in &self.hosts {
            if let Some(slot) = doc.pointer_mut(&format!("{path}/children")) {
                *slot = serde_json::json!([{"type": "comment", "form": "line", "value": ""}]);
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

    /// The path in the copy of a path in the supplied tree, or `None` in a body that was empty.
    pub(crate) fn forward(&self, path: &str) -> Option<String> {
        let mut above = (path.match_indices('/')).filter_map(|(at, _)| path.get(..at));
        let is_gone = above.any(|above| self.hosts.contains(above));
        (!is_gone).then(|| path.to_string())
    }

    /// `settings` with the layout of the nodes that the copy holds.
    pub(crate) fn moved_settings(&self, settings: &Settings) -> Settings {
        let moved = |layout: &Vec<facts::Entry>| moved_layout(layout, |path| self.forward(path));
        Settings {
            layout: settings.layout.as_ref().map(moved),
            ..settings.clone()
        }
    }

    /// The losses `entries` of the write of the copy, with those of the empty bodies in place of any at them or at
    /// their comments, which the tree `doc` does not have.
    fn with_losses(&self, doc: V<'_>, mut entries: Vec<Entry>) -> Vec<Entry> {
        if self.hosts.is_empty() {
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
        !self.hosts.is_empty() || !self.refused.is_empty()
    }
}

/// The paths of the extensions whose fallback was written, as `entry` shows. A lost item before an inline extension
/// shifts the comparison, so a loss at it or in its fallback proves nothing without the mark of the entry.
fn written_fallbacks<'e>(doc: V<'e>, entry: &'e Entry) -> impl Iterator<Item = &'e str> {
    let path = entry.path.as_deref().unwrap_or("");
    let is_block =
        move |at: &&str| pointer(doc, at).is_some_and(|n| kind(n) == NodeKind::BlockExtension);
    let above = (path.match_indices("/fallback/")).filter_map(move |(at, _)| path.get(..at));
    (above.filter(is_block)).chain(entry.holds_fallback.then_some(path))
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
/// read back (C2-X-023) may leave a body empty or hold one, so the tree is then written again.
pub(crate) fn with_filled_bodies<S>(
    doc: V<'_>,
    mut write: impl FnMut(Option<&EmptyBodies>) -> (S, Vec<Entry>),
) -> (S, Vec<Entry>) {
    let mut bodies = EmptyBodies::of(doc, HashSet::new());
    loop {
        let (source, entries) = write(bodies.changes().then_some(&bodies));
        let mut refused = bodies.refused.clone();
        for entry in &entries {
            let written = written_fallbacks(doc, entry).filter(|path| has_source(doc, path));
            refused.extend(written.map(str::to_string));
        }
        if refused.len() > bodies.refused.len() {
            let next = EmptyBodies::of(doc, refused);
            if !next.hosts.is_subset(&bodies.hosts) {
                bodies = next;
                continue;
            }
        }
        return (source, bodies.with_losses(doc, entries));
    }
}
