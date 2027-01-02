//! C2-W-057: an item, a description or a term without content is written as its marker and an empty line comment. The
//! comment stands in for the content before the write, so the read-back compares the list around it as it is written. The
//! blank blocks and line breaks that open any other body are taken out before the write, so its first content takes the
//! place behind the marker (C2-W-117). A line of one CR is blank too (C2-W-016), but not where `fmt` writes a source back.

use super::blank_lines::Line;
use super::blank_scan::{BlankScan, BreakLead, Lead, Leads, fallback, is_attributed, is_qualified};
use super::flatten::may_hold_break;
use super::grammar::delimiter;
use super::lead_cuts::LeadCuts;
use super::line_block_comments::written_lists;
use super::located::{in_document_order, loss_entry};
use super::node::{children, kind, pointer, span, text, ty};
use super::trim::moved_layout;
use super::unhosted_fields::{field_losses, losses_below};
use super::{Settings, Value, facts, for_each_owned_node_mut};
use crate::api::{ByteRange, Entry, WriterMark};
use crate::ast::owned::{Children, Comment, Document, Node};
use crate::ast::{CommentForm, NodeKind};
use crate::view::{Arr, V};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// The bodies of a tree without content, by path, and the blank blocks and line breaks that open the others.
pub(crate) struct EmptyBodies {
    scan: BlankScan,
    /// The heading that opens the body around the node that is read.
    heading: Option<String>,
    /// Whether an attribute line is all that keeps the footnote around the node that is read.
    in_kept_note: bool,
    hosts: HashSet<String>,
    cuts: LeadCuts,
    /// The footnotes without content, whose marker alone reads back as text.
    notes: HashSet<String>,
    /// The texts behind a marker that lose the line breaks they start with, with the end of these.
    opened: HashMap<String, usize>,
    /// The losses of the bodies, of the blocks that are taken out, and of what they held.
    losses: Vec<Entry>,
    /// The losses of the values of the texts that lost a line break or a CR.
    values: Vec<Entry>,
    /// The losses of the attribute lines in a footnote that such a line keeps.
    lines: Vec<Entry>,
}

fn holds_cr(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text && text(node).contains('\r')
}

/// Whether the loss of the paragraph `node` is that of its breaks, pairs and CRs, and not its own (C2-W-124).
fn loses_content(node: V<'_>) -> bool {
    let mut is_plain = true;
    node.each(&mut |key, _| {
        is_plain = is_plain && matches!(key, "type" | "children" | "pos" | "id");
    });
    let is_text = |child: &V<'_>| kind(*child) == NodeKind::Text;
    let is_blank = |child: V<'_>| text(child).trim_matches([' ', '\t', '\r']).is_empty();
    is_plain
        && (children(node).iter()).any(|child| !is_text(&child) || holds_cr(child))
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
    /// No bodies yet. `crs`: whether a line of one CR is blank.
    fn new(crs: bool, refused: HashSet<String>) -> Self {
        Self {
            scan: BlankScan::new(crs, refused),
            heading: None,
            in_kept_note: false,
            hosts: HashSet::new(),
            cuts: LeadCuts::default(),
            notes: HashSet::new(),
            opened: HashMap::new(),
            losses: Vec::new(),
            values: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// The empty bodies of `doc`, in which the extensions at the paths `refused` leave their source.
    fn of(doc: V<'_>, crs: bool, refused: HashSet<String>) -> Self {
        let mut found = Self::new(crs, refused);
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

    /// Finds the blank bodies below `node`, and in `held` the paths of the extensions that the loss of a term covers.
    fn visit(&mut self, node: V<'_>, path: &str, held: &mut HashSet<String>) {
        if self.scan.is_empty(node, path) {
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
        if self.scan.is_empty_note(node, path) {
            self.notes.insert(path.to_string());
            self.lose(node, path.to_string());
        }
        let in_kept_note = self.in_kept_note;
        self.in_kept_note = in_kept_note || self.scan.is_kept_by_line(node, path);
        if in_kept_note {
            self.lose_kept(node, path);
        }
        // The breaks of a heading that opens a body are among those of the body.
        let is_lead = self.heading.take_if(|heading| heading == path).is_some();
        let leads = if kind(node) == NodeKind::Heading && !is_lead {
            Leads {
                breaks: self.scan.opening_breaks(node, path, false),
                ..Leads::default()
            }
        } else {
            self.scan.leads(node, path)
        };
        if leads.heading.is_some() {
            self.heading = leads.heading;
        }
        for Lead { nodes, slot, count } in leads.blocks {
            self.lose_blocks(nodes.iter().take(count), &slot, false);
            self.cuts.add(slot, count);
        }
        for lead in leads.breaks {
            self.lose_breaks(lead);
        }
        for (nodes, step) in written_lists(node, || self.scan.refused.contains(path)) {
            // C2-W-012: a caption is written on one line, where a CR between two blocks stays.
            let start = self.scan.start;
            if step.starts_with("caption") {
                self.scan.start = Line::Strict;
            }
            // What is taken out is lost already.
            let cut = self.cuts.count(&format!("{path}/{step}"));
            for (at, child) in nodes.iter().enumerate().skip(cut) {
                self.visit(child, &format!("{path}/{step}/{at}"), held);
            }
            self.scan.start = start;
        }
        self.in_kept_note = in_kept_note;
    }

    /// Loses what the line that keeps a footnote does not give back: it reads as text in front of the empty line of the CR,
    /// and a section has no spelling.
    fn lose_kept(&mut self, node: V<'_>, path: &str) {
        match kind(node) {
            NodeKind::Section => self.lose(node, path.to_string()),
            NodeKind::Paragraph if is_attributed(node) => {
                let mut fields = vec!["attrs", "lang"];
                fields.retain(|field| node.get(field).is_some());
                self.lines.extend(field_losses(node, path, &fields));
            }
            _ => {}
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
                    if loses_inline {
                        for (text, path) in self.scan.texts_with(children(block), &slot, &['\r']) {
                            self.lose(text, path);
                        }
                    }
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
            let mut broken = Vec::new();
            self.scan
                .add_texts_with(node, path, &['\n', '\r'], &mut broken);
            for (text, path) in broken {
                self.lose_value(text, &path);
            }
        }
        if let Some(text) = nodes.iter().nth(count).filter(|_| found.opened > 0) {
            let path = format!("{slot}/{count}");
            self.lose_value(text, &path);
            self.opened.insert(path, found.opened);
        }
        self.cuts.add(slot, count);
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
        for path in &self.scan.refused {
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
        for (path, end) in &self.opened {
            let Some(value) = doc.pointer_mut(&format!("{path}/value")) else {
                continue;
            };
            let kept = (value.as_str()).and_then(|text| text.get(*end..));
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
                Node::BlockExtension(n) if self.scan.refused.contains(path) => n.source = None,
                Node::InlineExtension(n) if self.scan.refused.contains(path) => n.source = None,
                Node::Text(n) => {
                    if let Some(end) = self.opened.get(path) {
                        n.value = n.value.get(*end..).unwrap_or("").into();
                    }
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
        if !self.fills() && self.losses.is_empty() && self.lines.is_empty() {
            return entries;
        }
        let lines = self.written_lines(&entries);
        let place = |entry: &Entry| (entry.code.as_str().to_string(), entry.path.clone());
        let own = || {
            self.losses
                .iter()
                .chain(&self.values)
                .chain(lines.iter().copied())
        };
        let lost: HashSet<_> = own().map(place).collect();
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            // The copy holds the comment alone there, so what stands below a host is that or a source that gave way.
            !(self.is_below_host(path) || lost.contains(&place(entry)))
        });
        entries.extend(own().cloned());
        in_document_order(doc, entries)
    }

    /// The losses of the attribute lines that are written: the loss of a paragraph in `entries` covers its line.
    fn written_lines(&self, entries: &[Entry]) -> Vec<&Entry> {
        let lost: HashSet<_> = (entries.iter())
            .filter(|entry| entry.code == "structure-unspellable")
            .filter_map(|entry| entry.path.as_deref())
            .collect();
        let is_written = |line: &&Entry| {
            let node = line.path.as_deref().and_then(|path| path.rsplit_once('/'));
            node.is_some_and(|(node, _)| !lost.contains(node))
        };
        self.lines.iter().filter(is_written).collect()
    }

    /// Whether the marks around the extension at `path`, which gives way to its fallback, may be left without content.
    fn may_empty_mark(&self, doc: V<'_>, path: &str) -> bool {
        let is_blank = |node| {
            self.scan
                .line_behind(node, &|| path.to_string(), self.scan.start)
                != Line::Content
        };
        pointer(doc, path).is_some_and(is_blank) && stands_in_marks(doc, path)
    }

    fn changes(&self) -> bool {
        self.fills() || !self.scan.refused.is_empty()
    }

    /// Whether the copy has a comment more, or a node or a line break less.
    fn fills(&self) -> bool {
        !(self.hosts.is_empty() && self.cuts.is_empty() && self.opened.is_empty())
    }

    /// Whether the blank bodies are those of `other`. A paragraph that was cut may be all that keeps its note now.
    fn has_places_of(&self, other: &Self) -> bool {
        self.hosts == other.hosts
            && self.notes == other.notes
            && self.opened == other.opened
            && self.cuts == other.cuts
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
/// `crs`: whether a line of one CR is blank.
pub(crate) fn with_filled_bodies<S>(
    doc: V<'_>,
    crs: bool,
    limited: bool,
    mut write: impl FnMut(Option<&EmptyBodies>) -> (S, Vec<Entry>),
) -> (S, Vec<Entry>) {
    let mut bodies = EmptyBodies::of(doc, crs, HashSet::new());
    // The copy has no source at a refused path, so the write of it need not report the extension.
    let mut given_way = Vec::new();
    loop {
        let (source, mut entries) = write(bodies.changes().then_some(&bodies));
        for path in entries.iter_mut().filter_map(|entry| entry.path.as_mut()) {
            if let Cow::Owned(supplied) = bodies.cuts.supplied_path(path) {
                *path = supplied;
            }
        }
        let mut refused = bodies.scan.refused.clone();
        // A lost item shifts the comparison, so the loss of an extension behind it is no proof without the mark.
        for entry in entries
            .iter_mut()
            .filter(|entry| entry.mark == WriterMark::Fallback)
        {
            entry.mark = WriterMark::None;
            if let Some(path) = entry.path.clone().filter(|path| has_source(doc, path)) {
                refused.insert(path);
                given_way.push(entry.clone());
            }
        }
        if refused.len() > bodies.scan.refused.len() {
            let breaks = limited
                && (refused.difference(&bodies.scan.refused))
                    .filter_map(|path| pointer(doc, path))
                    .any(|node| may_hold_break(fallback(node).0));
            let next = EmptyBodies::of(doc, crs, refused);
            let mut new = next.scan.refused.difference(&bodies.scan.refused);
            let empties = new.any(|path| next.may_empty_mark(doc, path));
            if breaks || empties || !next.has_places_of(&bodies) {
                bodies = next;
                continue;
            }
            // The fallback may hold the line that keeps a footnote.
            bodies = next;
        }
        let known: HashSet<_> = entries.iter().map(|entry| entry.path.clone()).collect();
        given_way.retain(|entry| !known.contains(&entry.path));
        entries.append(&mut given_way);
        for entry in &mut entries {
            let path = entry.path.as_ref();
            let is_refused = path.is_some_and(|path| bodies.scan.refused.contains(path));
            entry.mark = if is_refused {
                WriterMark::Fallback
            } else {
                WriterMark::None
            };
        }
        return (source, bodies.with_losses(doc, entries));
    }
}
