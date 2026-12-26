//! C2-W-012, C2-W-117: blocks in a caption or a table cell have no spelling, so the writer writes their text. It
//! writes a copy of the tree in which the slot holds that text as one paragraph, which gets the escapes of any other
//! content (carve-js `write-flatten.ts`), and maps the losses of the copy back.

use super::captions::Part;
use super::inline::holds_nothing;
use super::inline::is_inline_node;
use super::node::{
    N, attrs, caption, children, for_each_slot, has, id, is_break, is_inline_parent, list, s, text,
    title,
};
use super::state::{Writer, lose};
use super::{Pool, facts};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::node::kind;
use serde_json::{Map, Value, json};

mod cell_marks;
use cell_marks::{has_split_mark, ruby_pairs, slot};
pub(super) use cell_marks::{holds_break, is_mark};
mod line_feeds;
use line_feeds::{LineFeeds, line_feed_node, lose_line_feeds};
mod row_limit;
pub(super) use row_limit::{EMPTY_CELLS, may_hold_break, may_pass_row_limit};
mod spelled;
use spelled::{spelled, with_field};

/// A node of the paragraph that stands in a slot.
enum Out<'t> {
    /// Text of the pass's own, whose loss is that of the block around it.
    Text(String),
    Break,
    /// A node of the tree as it is.
    Kept(N<'t>),
    /// A raw block as raw inline content.
    Raw(N<'t>),
    /// An inline node of the tree with its content as a parse gives it.
    Parent(N<'t>, Vec<Out<'t>>),
    /// One side of a mark around a hard break of a cell. An id names one element, so only the first part keeps it.
    Part {
        node: N<'t>,
        content: Vec<Out<'t>>,
        first: bool,
    },
    /// A ruby of a cell with the split content of each base, or `None` where the pair stays.
    Ruby(N<'t>, Vec<Option<Vec<Out<'t>>>>),
}

struct Slot<'t> {
    node: N<'t>,
    content: Vec<Out<'t>>,
    /// The block of the slot stays, and only marks in it are split.
    split: bool,
}

/// The node of the tree a node of the copy stands for; `same` where it is that node rather than one made for it.
#[derive(Clone, Copy)]
struct Origin<'t> {
    node: Option<N<'t>>,
    same: bool,
    /// The node of the copy is one side of `node`, a mark around a hard break.
    part: bool,
}

impl<'t> Origin<'t> {
    const fn of(node: Option<N<'t>>, same: bool) -> Self {
        Self {
            node,
            same,
            part: false,
        }
    }
}

#[derive(Default)]
pub struct Flat<'t> {
    slots: Vec<Slot<'t>>,
    /// The index in `slots` of each slot, by its node.
    index: AddrMap<usize, usize>,
    /// What the pass could not keep, with the field of a node it dropped.
    lost: Vec<(N<'t>, Option<&'static str>)>,
    /// The texts of flattened cells that hold a line feed, by their table, since only a delimited one can hold it.
    line_feeds: LineFeeds<'t>,
    /// Those of the slot that is read.
    slot_line_feeds: Vec<N<'t>>,
    /// C2-L-035: the hard breaks of the rows past the limit, which the copy holds as soft breaks.
    past: AddrSet<usize>,
}

fn is_table_cell(node: V<'_>) -> bool {
    kind(node) == NodeKind::TableCell
}

fn is_blank_text(value: &str) -> bool {
    value
        .bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

/// Whether the writer writes nothing for `node` but a blank.
pub(super) fn is_blank(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Text => attrs(node).is_none() && is_blank_text(text(node)),
        NodeKind::SoftBreak => attrs(node).is_none(),
        NodeKind::SmallCaps => children(node).iter().all(is_blank),
        _ => holds_nothing(node),
    }
}

/// [`is_blank`] of a node of the paragraph that stands in a slot.
fn is_blank_out(node: &Out<'_>) -> bool {
    match node {
        Out::Text(value) => is_blank_text(value),
        Out::Break => true,
        Out::Kept(node) | Out::Parent(node, _) => is_blank(*node),
        Out::Raw(_) | Out::Part { .. } | Out::Ruby(..) => false,
    }
}

/// A break run before other caption content needs normalization before planning.
fn has_leading_break_run(block: V<'_>) -> bool {
    let inline = children(block);
    let leading = inline
        .iter()
        .take_while(|node| is_break(Some(*node)))
        .count();
    leading > 0 && leading < inline.len()
}

/// Whether source can hold the blocks of the slot as they are. C2-B-146: a caption line needs content.
fn is_spelled(slot: V<'_>) -> bool {
    let blocks = children(slot);
    let Some(block) = blocks.single() else {
        return blocks.is_empty();
    };
    if is_table_cell(slot) {
        kind(block) == NodeKind::CellParagraph
    } else {
        kind(block) == NodeKind::Paragraph
            && !has(block, "caption")
            && !children(block).iter().all(is_blank)
            && !has_leading_break_run(block)
    }
}

/// Whether the pass changes the content of `slot`.
fn is_rewritten(slot: V<'_>) -> bool {
    !is_spelled(slot) || has_split_mark(slot)
}

/// Whether `node`, read off in a walk of the whole tree, is a slot with content that source cannot hold.
pub(super) fn is_block_slot(node: V<'_>, k: NodeKind) -> bool {
    matches!(k, NodeKind::TableCell | NodeKind::Caption) && is_rewritten(node)
}

/// Every caption and cell below `doc` that holds content of the document itself, with the table around it, and every
/// row of a table.
fn slots(doc: N<'_>) -> (Vec<(N<'_>, Option<N<'_>>)>, Vec<N<'_>>) {
    let mut found = Vec::new();
    let mut rows = Vec::new();
    let mut pending = vec![(doc, None)];
    while let Some((node, table)) = pending.pop() {
        let table = if kind(node) == NodeKind::Table {
            Some(node)
        } else {
            table
        };
        if kind(node) == NodeKind::TableRow {
            rows.push(node);
        }
        let mut push = |child| match kind(child) {
            // A slot that source can hold has one leaf of inline content, so nothing below it is a slot.
            NodeKind::Caption | NodeKind::TableCell => {
                if is_rewritten(child) {
                    found.push((child, table));
                }
            }
            NodeKind::Paragraph if !has(child, "caption") => {}
            NodeKind::Paragraph => pending.push((child, table)),
            _ if is_inline_parent(child) => {}
            _ => pending.push((child, table)),
        };
        if kind(node) == NodeKind::Paragraph {
            caption(node).into_iter().for_each(push);
        } else {
            for_each_slot(node, false, &mut |nodes, _, _| {
                nodes.iter().for_each(&mut push);
            });
        }
    }
    (found, rows)
}

/// The text of a verbatim block on one line.
fn one_line(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if !matches!(c, ' ' | '\t' | '\r' | '\n') {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.strip_prefix(' ')
        .unwrap_or(&out)
        .trim_end_matches(' ')
        .to_string()
}

/// A line comment ends its line, so what follows it starts the next one.
fn ends_line(node: &Out<'_>) -> bool {
    match node {
        Out::Break => true,
        Out::Kept(n) => is_break(Some(*n)) || is_line_comment(*n),
        _ => false,
    }
}

fn is_line_comment(node: V<'_>) -> bool {
    kind(node) == NodeKind::Comment && s(node, "form") != Some("braced")
}

fn is_empty_text(node: &Out<'_>) -> bool {
    match node {
        Out::Text(value) => value.is_empty(),
        Out::Kept(n) => kind(*n) == NodeKind::Text && text(*n).is_empty(),
        _ => false,
    }
}

/// C2-W-012: the contents of former blocks with a space between them.
fn join<'t>(parts: Vec<Vec<Out<'t>>>) -> Vec<Out<'t>> {
    let mut out: Vec<Out<'t>> = Vec::new();
    for part in parts {
        if part.iter().all(is_empty_text) {
            continue;
        }
        match out.last() {
            None | Some(Out::Break) => {}
            Some(Out::Kept(last)) if is_break(Some(*last)) => {}
            Some(last) if ends_line(last) => out.push(Out::Break),
            Some(_) => out.push(Out::Text(" ".into())),
        }
        if out.is_empty() {
            out = part;
        } else {
            out.extend(part);
        }
    }
    out
}

fn kept(nodes: Arr<'_>) -> Vec<Out<'_>> {
    nodes.iter().map(Out::Kept).collect()
}

fn verbatim(node: N<'_>) -> Vec<Out<'_>> {
    match kind(node) {
        NodeKind::CodeBlock => vec![Out::Text(one_line(text(node)))],
        NodeKind::RawBlock => vec![Out::Raw(node)],
        _ => Vec::new(),
    }
}

impl<'t> Flat<'t> {
    /// One leading hard break can occupy the caption mark; the other leading breaks cannot.
    fn normalize_caption_breaks(&mut self, content: &mut Vec<Out<'t>>) {
        let leading = content
            .iter()
            .take_while(|node| match node {
                Out::Kept(node) => is_break(Some(*node)),
                Out::Break => true,
                _ => false,
            })
            .count();
        if leading == 0 || leading == content.len() {
            return;
        }
        let mut removed: Vec<_> = content.drain(..leading).collect();
        let hard = removed.iter().position(|node| {
            matches!(node,
            Out::Kept(n) if kind(*n) == NodeKind::HardBreak)
        });
        for (at, node) in removed.iter().enumerate() {
            if Some(at) != hard
                && let Out::Kept(node) = node
            {
                self.lost.push((*node, None));
            }
        }
        if let Some(at) = hard {
            content.insert(0, removed.remove(at));
        }
    }

    /// The parts of `node` in the order a page shows them: its label and title, the caption of a table, its content,
    /// its caption.
    fn parts(&mut self, node: N<'t>) -> Vec<Vec<Out<'t>>> {
        let mut out = Vec::new();
        if let Some(label) = s(node, "groupLabel") {
            out.push(vec![Out::Text(label.to_string())]);
        }
        if let Some(title) = title(node) {
            out.push(kept(title));
        }
        let cap = caption(node);
        let first = kind(node) == NodeKind::Table;
        if let Some(cap) = cap.filter(|_| first) {
            out.push(self.nested(cap));
        }
        if is_inline_parent(node) {
            out.push(kept(children(node)));
        } else {
            out.push(verbatim(node));
            // C2-A-175: an extension is its fallback.
            let blocks = if kind(node) == NodeKind::BlockExtension {
                list(node, "fallback").unwrap_or_else(Arr::empty)
            } else {
                children(node)
            };
            let parts = blocks.iter().map(|child| self.nested(child)).collect();
            out.push(join(parts));
        }
        if let Some(cap) = cap.filter(|_| !first) {
            out.push(self.nested(cap));
        }
        out
    }

    /// The content of a block below the slot. A line comment would take the block behind it, so it is left out.
    fn nested(&mut self, node: N<'t>) -> Vec<Out<'t>> {
        let line_comment = is_line_comment(node);
        if is_inline_node(kind(node)) && !line_comment {
            return vec![Out::Kept(node)];
        }
        self.lost.push((node, None));
        if line_comment {
            return Vec::new();
        }
        join(self.parts(node))
    }

    fn flatten(&mut self, slot: N<'t>) -> Vec<Out<'t>> {
        let blocks = children(slot);
        let sole = blocks.len() == 1;
        if is_table_cell(slot) || !sole {
            self.lost.push((slot, None));
        }
        if !is_table_cell(slot) {
            for block in blocks {
                if kind(block) != NodeKind::Paragraph {
                    self.lost.push((block, None));
                } else if sole && has(block, "role") {
                    self.lost.push((block, Some("role")));
                }
            }
        }
        let parts = blocks.iter().map(|block| join(self.parts(block))).collect();
        join(parts)
    }

    /// C2-I-102: the content of a cell stands on one line, so what ends a line there is a space.
    fn line_end(&mut self, node: &Out<'t>) {
        let Out::Kept(node) = *node else { return };
        if !is_break(Some(node)) {
            self.lost.push((node, None));
        } else if attrs(node).is_some() {
            self.lost.push((node, Some("attrs")));
        }
    }

    /// The content as a parse gives it: one node for each run of text.
    fn as_parsed(&mut self, nodes: Vec<Out<'t>>, in_cell: bool) -> Vec<Out<'t>> {
        let may_split = nodes.iter().filter(|_| in_cell);
        self.slot_line_feeds
            .extend(may_split.filter_map(line_feed_node));
        let mut out: Vec<Out<'t>> = Vec::with_capacity(nodes.len());
        for node in nodes {
            if in_cell && ends_line(&node) {
                self.line_end(&node);
                match out.last_mut() {
                    Some(Out::Text(last)) if last.ends_with(' ') => {}
                    Some(Out::Text(last)) => last.push(' '),
                    _ => out.push(Out::Text(" ".into())),
                }
                continue;
            }
            let value = match &node {
                Out::Text(value) => Some(value.as_str()),
                Out::Kept(n) if kind(*n) == NodeKind::Text && attrs(*n).is_none() => Some(text(*n)),
                _ => None,
            };
            if let Some(value) = value {
                if let Some(Out::Text(last)) = out.last_mut() {
                    last.push_str(value);
                } else {
                    out.push(Out::Text(value.to_string()));
                }
                continue;
            }
            out.push(match node {
                Out::Kept(n) if is_inline_parent(n) => {
                    Out::Parent(n, self.as_parsed(kept(children(n)), in_cell))
                }
                node => node,
            });
        }
        out
    }

    fn add(&mut self, slot: N<'t>, table: Option<N<'t>>) {
        let split = is_spelled(slot);
        let content = if split {
            self.split_cell(slot)
        } else {
            self.block_content(slot)
        };
        let texts = std::mem::take(&mut self.slot_line_feeds);
        if let Some(table) = table.filter(|_| !split && !texts.is_empty()) {
            self.line_feeds.entry(id(table)).or_default().extend(texts);
        }
        self.index.insert(id(slot), self.slots.len());
        self.slots.push(Slot {
            node: slot,
            content,
            split,
        });
    }

    /// The text of the blocks of `slot` as the content of one paragraph.
    fn block_content(&mut self, slot: N<'t>) -> Vec<Out<'t>> {
        // Flattening replaces block content with one text run. Keep losses of
        // original text fields that cannot survive that replacement.
        if !is_table_cell(slot) {
            let mut pending: Vec<_> = children(slot).iter().collect();
            while let Some(node) = pending.pop() {
                if kind(node) == NodeKind::Text && text(node).contains('\n') {
                    self.lost.push((node, Some("value")));
                }
                pending.extend(children(node));
            }
        }
        let parts = self.flatten(slot);
        let mut content = self.as_parsed(parts, is_table_cell(slot));
        if !is_table_cell(slot) {
            self.normalize_caption_breaks(&mut content);
        }
        if let Some(Out::Text(first)) = content.first_mut() {
            *first = first.trim_start_matches([' ', '\t']).to_string();
        }
        if let Some(Out::Text(last)) = content.last_mut() {
            last.truncate(last.trim_end_matches([' ', '\t']).len());
        }
        content.retain(|node| !is_empty_text(node));
        if !is_table_cell(slot) && content.iter().all(is_blank_out) {
            self.lose_blanks(&content);
            content.clear();
        }
        content
    }

    /// Reports the nodes of a caption that is left out because all of it is blank.
    fn lose_blanks(&mut self, content: &[Out<'t>]) {
        for node in content {
            if let Out::Kept(node) | Out::Parent(node, _) = node
                && kind(*node) != NodeKind::SoftBreak
            {
                self.lost.push((*node, None));
            }
        }
    }

    fn slot(&self, node: V<'_>) -> Option<&Slot<'t>> {
        if !matches!(kind(node), NodeKind::TableCell | NodeKind::Caption) {
            return None;
        }
        self.index.get(&id(node)).and_then(|&at| self.slots.get(at))
    }

    /// The copy of `value` with the text of the slots in their place.
    fn copy(&self, value: V<'t>) -> Value {
        if let Some(slot) = self.slot(value) {
            if let Some(block) = children(value).single().filter(|_| slot.split) {
                let block = with_field(
                    block,
                    "children",
                    spelled(&slot.content, &self.past),
                    &self.past,
                );
                return with_field(value, "children", json!([block]), &self.past);
            }
            let paragraph = if is_table_cell(value) {
                "cell_paragraph"
            } else {
                "paragraph"
            };
            let nodes = if slot.content.is_empty() {
                json!([])
            } else {
                json!([{ "type": paragraph, "children": spelled(&slot.content, &self.past) }])
            };
            return with_field(value, "children", nodes, &self.past);
        }
        if let Some(items) = value.as_array() {
            return Value::Array(items.iter().map(|item| self.copy(item)).collect());
        }
        // No slot stands below inline content or below a value without a type.
        if !value.may_hold_nodes() || (is_inline_parent(value) && !has(value, "caption")) {
            return value.to_value();
        }
        let mut map = Map::new();
        value.each(&mut |key, field| {
            map.insert(key.to_string(), self.copy(field));
        });
        Value::Object(map)
    }

    /// Calls `f` with each node of `copy`, the copy of `doc`, and the node it stands for.
    fn each_origin(&self, copy: N<'t>, doc: N<'t>, f: &mut dyn FnMut(N<'t>, Origin<'t>)) {
        let mut pending = vec![(copy, doc)];
        while let Some((copy, node)) = pending.pop() {
            let same = Some(node);
            f(copy, Origin::of(same, true));
            if let Some(slot) = self.slot(node) {
                slot.each_origin(copy, f, &mut pending);
                continue;
            }
            let mut of_node = Vec::new();
            for_each_slot(node, true, &mut |nodes, _, _| of_node.extend(nodes.iter()));
            let mut of_node = of_node.into_iter();
            for_each_slot(copy, true, &mut |nodes, _, _| {
                pending.extend(nodes.iter().zip(of_node.by_ref()));
            });
        }
    }

    /// Records the only block of each caption written as its text (C2-W-124).
    fn note_captions(&self, w: &mut Writer<'t>, copy: N<'t>, doc: N<'t>) {
        let sole = |slot: &Slot<'t>| {
            let block = children(slot.node).single()?;
            (!is_table_cell(slot.node)
                && kind(block) != NodeKind::Paragraph
                && !slot.content.is_empty())
            .then_some(block)
        };
        if !self.slots.iter().any(|slot| sole(slot).is_some()) {
            return;
        }
        self.each_origin(copy, doc, &mut |copy, origin| {
            let block = origin.node.and_then(|n| self.slot(n)).and_then(sole);
            if let (Some(block), Some(paragraph)) = (block, children(copy).single())
                && kind(copy) == NodeKind::Caption
            {
                let text = String::new();
                w.caption_parts.insert(id(paragraph), Part { block, text });
            }
        });
    }

    /// The sidecar entries at their places in the copy; those of the text in a slot are gone.
    fn forward_layout(
        &self,
        copy: N<'t>,
        doc: N<'t>,
        layout: &[facts::Entry],
    ) -> Vec<facts::Entry> {
        let mut nodes: AddrMap<usize, N<'t>> = AddrMap::default();
        self.each_origin(copy, doc, &mut |copy, origin| {
            if let Some(node) = origin.node.filter(|_| origin.same) {
                nodes.insert(id(node), copy);
            }
        });
        let at = |path: &str| nodes.get(&id(facts::node_at(doc, path)?)).copied();
        let wraps = layout.iter().filter_map(|e| e.facts.wraps.as_ref());
        let paths = layout
            .iter()
            .map(|e| &e.path)
            .chain(wraps.flatten().map(|wrap| &wrap.path));
        let wanted: AddrSet<usize> = paths.filter_map(|path| at(path)).map(id).collect();
        let places = super::node::places(copy, &wanted);
        layout
            .iter()
            .filter_map(|entry| {
                let (path, _) = places.get(&id(at(&entry.path)?))?;
                let mut entry = facts::Entry {
                    path: path.clone(),
                    ..entry.clone()
                };
                if let Some(wraps) = &mut entry.facts.wraps {
                    wraps.retain_mut(|wrap| {
                        let place = at(&wrap.path).and_then(|node| places.get(&id(node)));
                        if let Some((path, _)) = place {
                            wrap.path.clone_from(path);
                        }
                        place.is_some()
                    });
                }
                Some(entry)
            })
            .collect()
    }

    /// Moves the losses of the write of `copy` to `doc` and reports the blocks of the slots.
    pub fn restore(&self, w: &mut Writer<'t>, copy: N<'t>, doc: N<'t>) {
        let mut origins: AddrMap<usize, Option<Origin<'t>>> = AddrMap::default();
        let reported = w.sp.losses.iter().filter_map(|loss| loss.node);
        let images = w.unknown_alts.iter().chain(&w.unknown_srcs).copied();
        let cells = w.sources.cell_rows.keys().copied();
        let starts = w.wrap_starts.iter().flatten().copied();
        let points = w
            .wrap_points
            .iter()
            .flat_map(|points| points.keys().copied());
        let held = w.sources.held_breaks.iter().copied();
        let tables = w.sources.delimited_tables.iter().copied();
        let unread = w.read_forms.unread.iter().copied();
        let rows = cells.chain(held).chain(starts).chain(points);
        let rows = rows.chain(tables).chain(unread);
        origins.extend(reported.chain(images).chain(rows).map(|n| (n, None)));
        if let Some(edges) = &w.boundaries {
            origins.extend(edges.keys().map(|n| (n, None)));
        }
        if !origins.is_empty() {
            self.each_origin(copy, doc, &mut |copy, origin| {
                if let Some(found) = origins.get_mut(&id(copy)) {
                    *found = Some(origin);
                }
            });
        }
        let moved = |n: usize| origins.get(&n).copied().flatten();
        let to = |n: usize| moved(n).and_then(|origin| origin.node).map(id);
        if let Some(edges) = &mut w.boundaries {
            edges.relocate(to);
        }
        let lost = std::mem::take(&mut w.sp.lost.0);
        w.sp.lost.0 = (lost.into_iter())
            .filter_map(|(n, places)| {
                let node = moved(n).filter(|origin| origin.same)?.node?;
                Some((id(node), places))
            })
            .collect();
        let mut of_parts = Vec::new();
        w.sp.losses.retain_mut(|loss| {
            // A loss of the copy with no node in it stays at the document.
            let Some(origin) = loss.node.and_then(moved) else {
                return true;
            };
            if let Some(mark) = origin.node.filter(|_| origin.part) {
                of_parts.push((mark, loss.step.take()));
                return false;
            }
            loss.node = origin.node.map(id);
            loss.node.is_some()
        });
        // A mark is lost once for all its parts.
        for (mark, step) in of_parts {
            let field = step.as_deref().and_then(|step| step.strip_prefix('/'));
            lose(w, mark, field);
        }
        w.unknown_alts = w.unknown_alts.iter().copied().filter_map(to).collect();
        w.unknown_srcs = w.unknown_srcs.iter().copied().filter_map(to).collect();
        let cells = std::mem::take(&mut w.sources.cell_rows);
        w.sources.cell_rows = (cells.into_iter())
            .filter_map(|(cell, rows)| Some((to(cell)?, rows)))
            .collect();
        let held = std::mem::take(&mut w.sources.held_breaks);
        w.sources.held_breaks = held.into_iter().filter_map(to).collect();
        // The line of the row goes on behind a break that is written as a space.
        w.sources.held_breaks.extend(&self.past);
        if let Some(starts) = &mut w.wrap_starts {
            *starts = starts.iter().copied().filter_map(to).collect();
        }
        if let Some(points) = &mut w.wrap_points {
            *points = (points.drain())
                .filter_map(|(text, points)| Some((to(text)?, points)))
                .collect();
        }
        let tables = w.sources.delimited_tables.iter().copied();
        w.sources.delimited_tables = tables.filter_map(to).collect();
        let unread = w.read_forms.unread.iter().copied();
        w.read_forms.unread = unread.filter_map(to).collect();
        self.report(w, doc);
    }

    /// Reports the blocks of the slots and the line feeds that their tables do not hold.
    fn report(&self, w: &mut Writer<'t>, doc: N<'t>) {
        for &(node, field) in &self.lost {
            lose(w, node, field);
        }
        lose_line_feeds(w, doc, &self.line_feeds);
    }
}

impl<'t> Slot<'t> {
    /// [`Flat::each_origin`] below the copy of the slot; nodes that stand as they are go to `pending`.
    fn each_origin(
        &self,
        copy: N<'t>,
        f: &mut dyn FnMut(N<'t>, Origin<'t>),
        pending: &mut Vec<(N<'t>, N<'t>)>,
    ) {
        let Some(paragraph) = children(copy).first() else {
            return;
        };
        // The paragraph of a caption stands for its first block.
        let node = if is_table_cell(self.node) && !self.split {
            Some(self.node)
        } else {
            children(self.node).first()
        };
        let same = self.split;
        f(paragraph, Origin::of(node, same));
        let mut lists = vec![(children(paragraph), &self.content)];
        while let Some((copies, content)) = lists.pop() {
            for (copy, out) in copies.iter().zip(content) {
                let node = match out {
                    Out::Kept(node) => {
                        pending.push((copy, *node));
                        continue;
                    }
                    Out::Parent(node, inner)
                    | Out::Part {
                        node,
                        content: inner,
                        ..
                    } => {
                        lists.push((children(copy), inner));
                        // The fallback of an extension stands as it is.
                        let fallback = slot(copy, "fallback").iter();
                        pending.extend(fallback.zip(slot(*node, "fallback")));
                        Some(*node)
                    }
                    Out::Ruby(node, bases) => {
                        let pairs = ruby_pairs(copy).iter().zip(ruby_pairs(*node));
                        for ((copy, pair), base) in pairs.zip(bases) {
                            let Some(base) = base else {
                                pending.push((copy, pair));
                                continue;
                            };
                            f(copy, Origin::of(Some(pair), false));
                            lists.push((slot(copy, "base"), base));
                            pending.extend(
                                slot(copy, "annotation")
                                    .iter()
                                    .zip(slot(pair, "annotation")),
                            );
                        }
                        Some(*node)
                    }
                    Out::Raw(node) => Some(*node),
                    Out::Text(_) | Out::Break => None,
                };
                let origin = Origin::of(node, false);
                let part = matches!(out, Out::Part { .. });
                f(copy, Origin { part, ..origin });
            }
        }
    }
}

/// The text of the blocks of every caption and cell of `doc` that source cannot hold, with the copy of the tree that
/// holds it in their place, or `None` where there is none. `layout` tells which breaks a recorded row follows.
pub fn flatten<'t>(
    doc: N<'t>,
    pool: &'t Pool,
    layout: Option<&[facts::Entry]>,
) -> Option<(Flat<'t>, N<'t>)> {
    let (found, rows) = slots(doc);
    let mut flat = Flat::default();
    let (marks, blocks): (Vec<_>, Vec<_>) =
        found.into_iter().partition(|(slot, _)| is_spelled(*slot));
    for (slot, table) in blocks {
        flat.add(slot, table);
    }
    flat.limit_rows((doc, pool), &rows, layout);
    for (slot, table) in marks {
        flat.add(slot, table);
    }
    flat.add_limited(&rows);
    if flat.slots.is_empty() {
        return None;
    }
    let copy = V::Json(pool.json(flat.copy(doc)));
    Some((flat, copy))
}

impl<'t> Flat<'t> {
    /// Reads the sidecar and the captions of the copy into the writer.
    pub fn prepare(
        &self,
        w: &mut Writer<'t>,
        copy: N<'t>,
        doc: N<'t>,
        layout: Option<&[facts::Entry]>,
    ) {
        if let Some(entries) = layout {
            facts::read(w, copy, &self.forward_layout(copy, doc, entries));
        }
        self.note_captions(w, copy, doc);
    }
}
