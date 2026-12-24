//! C2-X-023, C2-W-006: an inline extension keeps its source form only where that form reads back at its place in the
//! output. A form that the content around it takes in is refused, and the group is written again with the fallback.

use super::groups::{group_source, write_group_rounds};
use super::inline::placed_form;
use super::node::{N, children, for_each_slot, id, s, span};
use super::repair::SavedGroup;
use super::state::Writer;
use super::{GroupReads, extension};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::HashMap;

/// A group is written again at most this often to settle one source per block. After that one write settles the rest.
const MAX_ROUNDS: usize = 8;
/// The characters that the repeated writes of a short group may take in total.
const MAX_WRITTEN: usize = 32_768;

/// The rounds of the group at `from`, again for each inline source that does not open at its place.
pub(super) fn write_group_at_place<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) -> usize {
    let unwritten = SavedGroup::unwritten(w);
    let (mut written, mut round) = (0, 0);
    loop {
        let at = write_group_rounds(w, doc, from, first, reported, reads);
        let losses = w.sp.losses.get(reported..).unwrap_or_default();
        // Without a loss the whole group reads back.
        if losses.is_empty() || losses.iter().any(|loss| loss.code == "writer-refused") {
            return at;
        }
        let group = children(doc).slice(from, at).unwrap_or_else(Arr::empty);
        let source = group_source(w, first && !w.blank_first);
        written += source.len();
        let closed = closed_sources(w, group, source, reads);
        if closed.is_empty() {
            return at;
        }
        let one_per_block = round < MAX_ROUNDS || written < MAX_WRITTEN;
        let mut settled = None;
        for place in closed {
            if !one_per_block || settled != Some(place.block) {
                w.sources.refused.insert(id(place.node));
                settled = Some(place.block);
            }
        }
        // The form of a pair depends on what the extensions in it write.
        w.kinds_below.clear();
        unwritten.clone().restore(w, reported, group);
        round += 1;
    }
}

/// An extension that the last write gave as its source form.
struct Placed<'t> {
    node: N<'t>,
    form: String,
    /// The block whose content holds it.
    block: usize,
}

/// The inline sources of `group` that open nothing in `source`, or open with other content.
fn closed_sources<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    source: String,
    reads: GroupReads<'_>,
) -> Vec<Placed<'t>> {
    let mut placed = Vec::new();
    for node in group {
        written_sources(w, node, (id(node), false), &mut placed);
    }
    if placed.is_empty() {
        return placed;
    }
    let text = source.clone();
    let open = reads.read(w, source, |w, parsed| {
        let mut found = Vec::new();
        opened(parsed, &mut found);
        open_places(w, &placed, &found, &text)
    });
    let mut open = open.into_iter();
    placed.retain(|_| !open.next().unwrap_or(true));
    placed
}

/// Adds the extensions below `node` that the last write gave as their source, in document order.
fn written_sources<'t>(
    w: &Writer<'t>,
    node: N<'t>,
    (block, in_cell): (usize, bool),
    out: &mut Vec<Placed<'t>>,
) {
    let k = kind(node);
    if k == NodeKind::Include {
        return;
    }
    let qualified = matches!(k, NodeKind::InlineExtension | NodeKind::BlockExtension)
        && s(node, "name").is_some_and(|name| name.contains('.'));
    if k == NodeKind::InlineExtension && qualified && !w.sources.gives_fallback(node) {
        if let Some(form) = super::inline::source_form(node) {
            let form = placed_form(form, in_cell);
            out.push(Placed { node, form, block });
        }
        return;
    }
    if k == NodeKind::BlockExtension && !w.sp.lost.contains(&id(node)) {
        return;
    }
    let block = if is_text_block(k) { id(node) } else { block };
    let in_cell = in_cell || k == NodeKind::TableCell;
    let falls_back = qualified && super::node::has(node, "fallback");
    for_each_slot(node, true, &mut |nodes, slot, _| {
        if slot.starts_with("fallback") == falls_back && !slot.starts_with("metadata") {
            for child in nodes {
                written_sources(w, child, (block, in_cell), out);
            }
        }
    });
}

/// Adds the core inline extensions below `node`.
fn opened<'p>(node: V<'p>, out: &mut Vec<V<'p>>) {
    if kind(node) == NodeKind::InlineExtension {
        out.push(node);
    }
    for_each_slot(node, true, &mut |nodes, _, _| {
        for child in nodes {
            opened(child, out);
        }
    });
}

/// Whether each of `placed` opens in `text`, whose parse holds the extensions `found` in document order.
fn open_places(w: &Writer<'_>, placed: &[Placed<'_>], found: &[V<'_>], text: &str) -> Vec<bool> {
    let mut next = 0;
    let mut searched: HashMap<&str, usize> = HashMap::new();
    let mut open = Vec::with_capacity(placed.len());
    for place in placed {
        let form = place.form.as_str();
        // The prefixes of a container stand in a form of several lines.
        if form.contains('\n') {
            open.push(true);
            continue;
        }
        // Where only the placed forms have this text, each stands at its own occurrence.
        let own = placed.iter().filter(|other| other.form == form).count();
        let start = (text.matches(form).count() == own).then(|| {
            let from = searched.get(form).copied().unwrap_or(0);
            let start = text.get(from..).and_then(|rest| rest.find(form));
            from + start.unwrap_or(0)
        });
        if let Some(start) = start {
            searched.insert(form, start + form.len());
        }
        let read = found.iter().enumerate().skip(next).find(|(_, read)| {
            let Some((begin, end)) = span(**read) else {
                return false;
            };
            start.is_none_or(|start| begin == start)
                && end >= begin + form.len()
                && text.get(begin..).is_some_and(|rest| rest.starts_with(form))
                && extension::holds_source_content(w, place.node, **read)
        });
        open.push(read.is_some());
        if let Some((at, read)) = read {
            // The extensions in its content are part of the source.
            let end = span(*read).map_or(0, |(_, end)| end);
            let inside = |n: &&V<'_>| span(**n).is_some_and(|(begin, _)| begin < end);
            next = at + found.iter().skip(at).take_while(inside).count();
        }
    }
    open
}

/// Whether the content of a node of `kind` settles on its own.
fn is_text_block(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Paragraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::CellParagraph
            | NodeKind::Line
    )
}
