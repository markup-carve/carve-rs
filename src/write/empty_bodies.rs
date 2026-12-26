//! C2-W-057: an item, a description or a term without content is written as its marker and an empty line comment. The
//! comment stands in for the content before the write, so the read-back compares the list around it as it is written. The
//! blank blocks and line breaks that open any other body are taken out before the write, so its first content takes the
//! place behind the marker (C2-W-117).

use super::flatten::may_hold_break;
use super::grammar::delimiter;
use super::lead_cuts::LeadCuts;
use super::line_block_comments::written_lists;
use super::located::{in_document_order, loss_entry};
use super::node::{caption, children, kind, list, pointer, s, span, text, ty};
use super::trim::moved_layout;
use super::unhosted_fields::{field_losses, losses_below};
use super::{Settings, Value, facts, for_each_owned_node_mut};
use crate::api::{ByteRange, Entry};
use crate::ast::owned::{Children, Comment, Document, Node};
use crate::ast::{CommentForm, NodeKind};
use crate::view::{Arr, V};
use std::borrow::Cow;
use std::collections::HashSet;

/// The bodies of a tree without content, by path, and the blank blocks and line breaks that open the others.
#[derive(Default)]
pub(crate) struct EmptyBodies {
    hosts: HashSet<String>,
    cuts: LeadCuts,
    /// The footnotes without content, whose marker alone reads back as text.
    notes: HashSet<String>,
    /// The texts behind a marker that lose the line breaks they start with.
    opened: HashSet<String>,
    /// The losses of the bodies, of the blocks that are taken out, and of what they held.
    losses: Vec<Entry>,
    /// The losses of the values of the texts that lost a line break.
    values: Vec<Entry>,
    /// The extensions that are written as their fallback, although they have a source.
    refused: HashSet<String>,
}

/// Whether `node` is a footnote, an item, a description or a term that is left with no content, or that blank blocks open.
pub(super) fn is_blank_body(node: V<'_>) -> bool {
    let bodies = EmptyBodies::default();
    if bodies.is_empty(node, "") || bodies.is_empty_note(node, "") {
        return true;
    }
    let (blocks, breaks) = bodies.leads(node, "");
    !blocks.is_empty() || !breaks.is_empty()
}

/// The end of the line breaks that open `text`, or 0.
fn opening_breaks(text: &str) -> usize {
    let mut end = 0;
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        // C2-B-010: a CR directly before a line feed is part of the line end.
        let line = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix('\n'));
        let Some(behind) = line else { return end };
        end = text.len() - behind.len();
        rest = behind;
    }
}

/// Whether `text` holds nothing but blanks and line ends.
fn is_blank_lines(text: &str) -> bool {
    let behind = text.get(opening_breaks(text)..).unwrap_or_default();
    behind.trim_matches([' ', '\t']).is_empty()
}

/// The first `count` blocks of `nodes`, which stand at the path `slot`.
struct Lead<'t> {
    nodes: Arr<'t>,
    slot: String,
    count: usize,
}

/// Blank inline nodes up to a line break in front of the first content of a body.
struct BreakLead<'t> {
    lead: Lead<'t>,
    /// Whether the nodes stand in small caps, whose loss names the breaks in them.
    in_caps: bool,
    /// Whether the text behind the nodes starts with a line break.
    opens_text: bool,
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
        for_each_held_at(node, &format!("{slot}/{at}"), which, lost);
    }
}

/// [`for_each_held`] of the one `node` at `path`.
fn for_each_held_at(node: V<'_>, path: &str, which: Held, lost: &mut dyn FnMut(V<'_>, String)) {
    let kind = kind(node);
    let is_named = match kind {
        NodeKind::InlineExtension => true,
        NodeKind::Text => false,
        NodeKind::SoftBreak => which == Held::All,
        _ => which != Held::Extensions,
    };
    if is_named {
        lost(node, path.to_string());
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
    } else {
        // The loss of a pair names no extension in it.
        for_each_held(
            children(node),
            &format!("{path}/children"),
            Held::Extensions,
            lost,
        );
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

    fn is_empty_note(&self, node: V<'_>, path: &str) -> bool {
        kind(node) == NodeKind::Footnote
            && self.are_bare(children(node), &|| format!("{path}/children"))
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

    /// What stands before the first content of the item, description, footnote or heading `node`: the bare blocks, also
    /// those in a section or an extension that gives that content, and the line breaks that open it. None where the body
    /// is empty. A heading that opens a body has its own breaks.
    fn leads<'t>(&self, node: V<'t>, path: &str) -> (Vec<Lead<'t>>, Vec<BreakLead<'t>>) {
        let (mut leads, mut breaks) = (Vec::new(), Vec::new());
        if kind(node) == NodeKind::Heading {
            let slot = format!("{path}/children");
            self.find_breaks(children(node), slot, false, &mut breaks);
            return (leads, breaks);
        }
        if !matches!(
            kind(node),
            NodeKind::ListItem | NodeKind::DefinitionDescription | NodeKind::Footnote
        ) {
            return (leads, breaks);
        }
        let (mut nodes, mut slot) = (children(node), format!("{path}/children"));
        loop {
            let first = (nodes.iter().enumerate())
                .find(|(at, block)| !self.is_bare(*block, &|| format!("{slot}/{at}")));
            let Some((count, first)) = first else {
                return (Vec::new(), breaks);
            };
            let path = format!("{slot}/{count}");
            if count > 0 {
                leads.push(Lead { nodes, slot, count });
            }
            let (own, step) = match kind(first) {
                NodeKind::Section => (children(first), "children"),
                NodeKind::BlockExtension if self.drops_source(first, &path) => fallback(first),
                NodeKind::Paragraph => {
                    self.find_breaks(
                        children(first),
                        format!("{path}/children"),
                        false,
                        &mut breaks,
                    );
                    break;
                }
                _ => break,
            };
            (nodes, slot) = (own, format!("{path}/{step}"));
        }
        (leads, breaks)
    }

    /// Adds to `found` the blank nodes up to the last line break in front of the first content of the inline nodes at
    /// `slot`, also those in that content. Returns whether it added any.
    fn find_breaks<'t>(
        &self,
        nodes: Arr<'t>,
        slot: String,
        in_caps: bool,
        found: &mut Vec<BreakLead<'t>>,
    ) -> bool {
        let is_blank = |(at, node): (usize, V<'t>)| self.is_blank(node, &|| format!("{slot}/{at}"));
        let Some(content) = nodes.iter().enumerate().position(|entry| !is_blank(entry)) else {
            return false;
        };
        let Some(first) = nodes.iter().nth(content) else {
            return false;
        };
        let opens_text = kind(first) == NodeKind::Text && opening_breaks(text(first)) > 0;
        let path = format!("{slot}/{content}");
        let opens_below = self.inner(first, &path).is_some_and(|(own, step)| {
            let is_caps = kind(first) == NodeKind::SmallCaps;
            self.find_breaks(own, format!("{path}/{step}"), is_caps, found)
        });
        let count = if opens_text || opens_below {
            content
        } else {
            (nodes.iter().take(content).enumerate())
                .filter(|(at, node)| self.breaks_line(*node, &format!("{slot}/{at}")))
                .next_back()
                .map_or(0, |(at, _)| at + 1)
        };
        if count > 0 || opens_text {
            found.push(BreakLead {
                lead: Lead { nodes, slot, count },
                in_caps,
                opens_text,
            });
        }
        count > 0 || opens_text || opens_below
    }

    /// The inline content that the writer writes in the place of the node at `path`, which has no form of its own.
    fn inner<'t>(&self, node: V<'t>, path: &str) -> Option<(Arr<'t>, &'static str)> {
        match kind(node) {
            NodeKind::SmallCaps => Some((children(node), "children")),
            NodeKind::InlineExtension if is_qualified(node) && self.drops_source(node, path) => {
                Some(fallback(node))
            }
            _ => None,
        }
    }

    /// Whether the blank inline node at `path` starts a line.
    fn breaks_line(&self, node: V<'_>, path: &str) -> bool {
        match kind(node) {
            NodeKind::Text => text(node).contains('\n'),
            NodeKind::SoftBreak => true,
            _ => self.inner(node, path).is_some_and(|(own, step)| {
                (own.iter().enumerate())
                    .any(|(at, child)| self.breaks_line(child, &format!("{path}/{step}/{at}")))
            }),
        }
    }

    /// Whether each of the inline nodes at `slot` leaves its line empty.
    fn are_blank(&self, nodes: Arr<'_>, slot: &dyn Fn() -> String) -> bool {
        (nodes.iter().enumerate())
            .all(|(at, node)| self.is_blank(node, &|| format!("{}/{at}", slot())))
    }

    /// Whether the inline node at `path` leaves its line empty.
    fn is_blank(&self, node: V<'_>, path: &dyn Fn() -> String) -> bool {
        match kind(node) {
            NodeKind::Text => is_blank_lines(text(node)),
            NodeKind::SoftBreak => true,
            NodeKind::SmallCaps => {
                self.are_blank(children(node), &|| format!("{}/children", path()))
            }
            NodeKind::InlineExtension => self.is_blank_extension(node, &path()),
            _ => self.holds_nothing(node, path),
        }
    }

    /// Whether the node at `path` is a pair whose content writes nothing (C2-W-117).
    fn holds_nothing(&self, node: V<'_>, path: &dyn Fn() -> String) -> bool {
        delimiter(kind(node)).is_some()
            && (children(node).iter().enumerate()).all(|(at, child)| {
                self.writes_nothing(child, &|| format!("{}/children/{at}", path()))
            })
    }

    fn writes_nothing(&self, node: V<'_>, path: &dyn Fn() -> String) -> bool {
        let own = |(nodes, step): (Arr<'_>, &str)| {
            (nodes.iter().enumerate()).all(|(at, child)| {
                self.writes_nothing(child, &|| format!("{}/{step}/{at}", path()))
            })
        };
        match kind(node) {
            NodeKind::Text => text(node).is_empty(),
            NodeKind::SmallCaps => own((children(node), "children")),
            NodeKind::InlineExtension => {
                is_qualified(node) && self.drops_source(node, &path()) && own(fallback(node))
            }
            _ => self.holds_nothing(node, path),
        }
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
        if self.is_empty_note(node, path) {
            self.notes.insert(path.to_string());
            self.lose(node, path.to_string());
        }
        let (blocks, breaks) = self.leads(node, path);
        for Lead { nodes, slot, count } in blocks {
            self.lose_blocks(nodes.iter().take(count), &slot, false);
            self.cuts.add(slot, count);
        }
        for lead in breaks {
            self.lose_breaks(lead);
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

    fn lose_breaks(&mut self, found: BreakLead<'_>) {
        let Lead { nodes, slot, count } = found.lead;
        let which = if found.in_caps { Held::Caps } else { Held::All };
        for (at, node) in nodes.iter().take(count).enumerate() {
            let path = format!("{slot}/{at}");
            let mut lost = |node: V<'_>, path: String| self.lose(node, path);
            for_each_held_at(node, &path, which, &mut lost);
            self.lose_values(node, &path);
        }
        if let Some(text) = nodes.iter().nth(count).filter(|_| found.opens_text) {
            let path = format!("{slot}/{count}");
            self.lose_value(text, &path);
            self.opened.insert(path);
        }
        self.cuts.add(slot, count);
    }

    /// Loses the values of the texts with a line feed in the blank inline `node` at `path`.
    fn lose_values(&mut self, node: V<'_>, path: &str) {
        if kind(node) == NodeKind::Text && text(node).contains('\n') {
            self.lose_value(node, path);
        }
        let Some((own, step)) = self.inner(node, path) else {
            return;
        };
        for (at, child) in own.iter().enumerate() {
            self.lose_values(child, &format!("{path}/{step}/{at}"));
        }
    }

    fn lose_value(&mut self, text: V<'_>, path: &str) {
        self.values.extend(field_losses(text, path, &["value"]));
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
        for path in &self.opened {
            let Some(value) = doc.pointer_mut(&format!("{path}/value")) else {
                continue;
            };
            let kept = (value.as_str()).and_then(|text| text.get(opening_breaks(text)..));
            if let Some(kept) = kept.map(str::to_string) {
                *value = kept.into();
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
                Node::Text(n) if self.opened.contains(path) => {
                    n.value = n.value.get(opening_breaks(&n.value)..).unwrap_or("").into();
                }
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

    /// Takes the blank nodes that open the slot of `node`, which stands at `path` in the supplied tree, out of it.
    fn cut_owned(&self, node: &mut Node, path: &str) {
        let (own, step) = match node {
            Node::ListItem(n) => (&mut n.children, "children"),
            Node::DefinitionDescription(n) => (&mut n.children, "children"),
            Node::Footnote(n) => (&mut n.children, "children"),
            Node::Section(n) => (&mut n.children, "children"),
            Node::Paragraph(n) => (&mut n.children, "children"),
            Node::Heading(n) => (&mut n.children, "children"),
            Node::SmallCaps(n) => (&mut n.children, "children"),
            Node::InlineExtension(n) => match &mut n.fallback {
                Some(own) => (own, "fallback"),
                None => (&mut n.children, "children"),
            },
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
        (!self.is_below_host(path))
            .then(|| self.cuts.written_path(path))
            .flatten()
    }

    fn is_below_host(&self, path: &str) -> bool {
        let mut above = (path.match_indices('/')).filter_map(|(at, _)| path.get(..at));
        above.any(|above| self.hosts.contains(above))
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
        if !self.fills() && self.notes.is_empty() {
            return entries;
        }
        let place = |entry: &Entry| (entry.code.as_str().to_string(), entry.path.clone());
        let own = || self.losses.iter().chain(&self.values);
        let lost: HashSet<_> = own().map(place).collect();
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            // The copy holds the comment alone there, so what stands below a host is that or a source that gave way.
            !(self.is_below_host(path) || lost.contains(&place(entry)))
        });
        entries.extend(own().cloned());
        in_document_order(doc, entries)
    }

    /// Whether the marks around the extension at `path`, which gives way to its fallback, may be left without content.
    fn may_empty_mark(&self, doc: V<'_>, path: &str) -> bool {
        let is_blank = |node| self.is_blank(node, &|| path.to_string());
        pointer(doc, path).is_some_and(is_blank) && stands_in_marks(doc, path)
    }

    fn changes(&self) -> bool {
        self.fills() || !self.refused.is_empty()
    }

    /// Whether the copy has a comment more, or a node or a line break less.
    fn fills(&self) -> bool {
        !(self.hosts.is_empty() && self.cuts.is_empty() && self.opened.is_empty())
    }

    /// Whether each blank body is one of `other`.
    fn is_within(&self, other: &Self) -> bool {
        self.hosts.is_subset(&other.hosts)
            && self.notes.is_subset(&other.notes)
            && self.opened.is_subset(&other.opened)
            && self.cuts.removed().is_subset(&other.cuts.removed())
    }
}

/// Whether the node at `path` stands in a pair, a heading or a caption, whose marks need content (C2-W-117).
fn stands_in_marks(doc: V<'_>, path: &str) -> bool {
    let mut above = path.match_indices('/').filter_map(|(at, _)| path.get(..at));
    above.any(|path| {
        pointer(doc, path).is_some_and(|node| {
            let kind = kind(node);
            delimiter(kind).is_some() || matches!(kind, NodeKind::Heading | NodeKind::Caption)
        })
    })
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
            let mut new = next.refused.difference(&bodies.refused);
            let empties = new.any(|path| next.may_empty_mark(doc, path));
            if breaks || empties || !next.is_within(&bodies) {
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
