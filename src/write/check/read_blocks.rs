//! C2-W-117: compares blocks that the source loses as nodes, or does not hold in their place, with what the parse gives
//! for them, so that the texts in and behind them are still compared.

use super::super::attrs::plain_block;
use super::super::inline::{is_blank_content, without_end_breaks, writes_no_content};
use super::super::node::{N, caption, children, id, list};
use super::super::raw_text;
use super::super::read_form::{
    ReadBlock, blank_line_parts, blank_lines, comments_in_front, form, is_split_table,
    leading_comments,
};
use super::super::state::Writer;
use super::blank_paragraphs::{holds_cr_lines, lose_blank_paragraph, takes_no_block};
use super::compare::{compare_block, compare_block_lines, compare_leaf_content, written_leaf};
use super::line_ends::lose_unwritten_end;
use super::{Check, RepairProcedure, escape_line_start};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::kind;

/// Compares `es` with the parse `as_` by what the parse meets for each of them. False where `es` reads back in its own
/// blocks.
pub(super) fn compare<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
) -> bool {
    if w.sp.lost.is_empty() && !es.iter().any(|e| is_split_table(w, e)) {
        return false;
    }
    let mut blocks = Vec::new();
    let mut comments: Vec<N<'t>> = Vec::new();
    let mut stand_ins = AddrSet::default();
    let mut differs = false;
    for e in es {
        if is_left_out(w, e) {
            differs = true;
            continue;
        }
        if is_split_table(w, e) {
            let read = form(w, e);
            differs = true;
            comments.extend(comments_in_front(e));
            blocks.extend(read.blocks.iter().flatten().cloned());
            stand_ins.extend(&read.stand_ins);
            continue;
        }
        if kind(e) == NodeKind::DefinitionList {
            let read = form(w, e);
            c.text_only += usize::from(read.is_mixed());
            if let Some(read_blocks) = &read.blocks {
                // C2-B-067, C2-W-124: no spelling keeps the list, so the group reads back where the texts of it do.
                c.inline_context.lost_blanks |= c.procedure == RepairProcedure::StageB;
                differs = true;
                blocks.extend(read_blocks.iter().cloned());
                stand_ins.extend(&read.stand_ins);
                continue;
            }
        }
        if let Some(parts) = blank_line_blocks(w, c, e) {
            differs = true;
            blocks.extend(parts);
            continue;
        }
        blocks.push(ReadBlock::Whole(e));
    }
    if !differs {
        return false;
    }
    let asked = Asked::of(c);
    compare_read(w, c, &blocks, as_);
    lose_at_framed(w, c, asked.losses);
    let changed: AddrSet<usize> = (c.losses.iter().skip(asked.losses))
        .filter(|(_, field)| field.is_some())
        .map(|(node, _)| id(*node))
        .collect();
    drop_stand_ins(c, &stand_ins, &asked);
    // No spelling keeps a comment in the table, and nothing else is lost for it.
    if c.procedure == RepairProcedure::StageB {
        // A place in a comment says that its value reads back changed.
        let unread = |node| (node, changed.contains(&id(node)).then_some(0));
        c.unread.extend(comments.into_iter().map(unread));
    } else {
        c.losses
            .extend(comments.into_iter().map(|node| (node, None)));
    }
    true
}

/// Moves the losses from `from` on that name a table without its comments to the table of the tree.
fn lose_at_framed(w: &Writer<'_>, c: &mut Check<'_>, from: usize) {
    for (node, field) in c.losses.split_off(from) {
        let V::Frame(frame) = node else {
            c.losses.push((node, field));
            continue;
        };
        if !w.sp.lost.contains_place(id(frame.node), field.as_deref()) {
            c.losses.push((frame.node, field));
        }
    }
}

/// C2-W-088, C2-W-124: what a paragraph or a heading reads back as where blank lines split it: itself up to the first one,
/// and a paragraph for each part behind. None where it reads back whole.
fn blank_line_blocks<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
) -> Option<Vec<ReadBlock<'t>>> {
    let is_leaf = matches!(kind(e), NodeKind::Paragraph | NodeKind::Heading);
    let is_split = is_leaf && caption(e).is_none() && !holds_cr_lines(e);
    if !is_split || c.procedure != RepairProcedure::StageB {
        return None;
    }
    let nodes = written_leaf(w, e);
    let mut lost = Vec::new();
    // The blank lines before the first text split nothing.
    let start = blank_lines(&nodes);
    let mut parts = blank_line_parts(nodes.get(start..)?, &mut lost).into_iter();
    let first: Vec<_> = nodes
        .iter()
        .take(start)
        .copied()
        .chain(parts.next()?)
        .collect();
    let mut blocks = vec![ReadBlock::Start(e, first)];
    for (comments, part) in parts.map(|part| leading_comments(&part)) {
        blocks.extend(comments);
        if !part.is_empty() {
            blocks.push(ReadBlock::Leaf(e, part));
        }
    }
    if blocks.len() == 1 {
        return None;
    }
    c.unread.extend(lost.into_iter().map(|node| (node, None)));
    let end = nodes.get(without_end_breaks(&nodes).len()..)?;
    lose_unwritten_end(c, end);
    Some(blocks)
}

/// Whether the writer left `node` out: a paragraph without children, or that holds only nodes that are left out, a
/// heading or term whose marker alone is text, or a lost extension whose fallback has no content.
fn is_left_out(w: &Writer<'_>, node: V<'_>) -> bool {
    if kind(node) == NodeKind::BlockExtension {
        return w.sp.lost.contains_place(id(node), None)
            && list(node, "fallback").is_none_or(|own| own.iter().all(is_blank_paragraph));
    }
    if kind(node) == NodeKind::Paragraph && holds_only_left_out(w, children(node)) {
        return plain_block(node).is_empty();
    }
    let is_blank = match kind(node) {
        NodeKind::Heading | NodeKind::DefinitionTerm => is_blank_content(children(node)),
        NodeKind::Paragraph => children(node).is_empty(),
        _ => false,
    };
    is_blank && w.is_lost(node)
}

/// Whether `nodes` hold a node that is left out, and nothing that is written.
fn holds_only_left_out(w: &Writer<'_>, nodes: Arr<'_>) -> bool {
    let is_break = |node| matches!(kind(node), NodeKind::Text | NodeKind::SoftBreak);
    nodes.iter().any(|node| !is_break(node)) && nodes.iter().all(|node| leaves_nothing(w, node))
}

/// Whether the inline `node` writes nothing. A lost extension is written as its fallback, also one with a source.
fn leaves_nothing(w: &Writer<'_>, node: V<'_>) -> bool {
    match list(node, "fallback") {
        Some(own) if w.is_lost(node) => is_blank_content(own),
        _ => writes_no_content(node),
    }
}

/// Whether the inline `node` is lost and writes nothing in its place.
pub(super) fn is_lost_without_trace(w: &Writer<'_>, node: V<'_>) -> bool {
    w.is_lost(node) && leaves_nothing(w, node)
}

/// Whether `node` is a paragraph that writes no text.
fn is_blank_paragraph(node: V<'_>) -> bool {
    kind(node) == NodeKind::Paragraph
        && plain_block(node).is_empty()
        && is_blank_content(children(node))
}

/// Reports `node` where it takes no block of the parse, see [`takes_no_block`]. False where it takes one.
fn lose_unread_block<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    (read, is_short): (Option<V<'_>>, bool),
) -> bool {
    if takes_no_block(node, read, is_short) {
        lose_blank_paragraph(w, c, node);
        return true;
    }
    let is_blank = is_short && is_blank_paragraph(node);
    if is_blank {
        c.losses.push((node, None));
    }
    is_blank
}

fn compare_read<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, blocks: &[ReadBlock<'t>], as_: Arr<'_>) {
    let mut read = as_.iter().peekable();
    let (mut skipped, mut split) = (0, 0);
    for block in blocks {
        if let ReadBlock::Whole(e) = block {
            let is_short = blocks.len() > as_.len() + skipped;
            if lose_unread_block(w, c, *e, (read.peek().copied(), is_short)) {
                skipped += 1;
                continue;
            }
        }
        let Some(a) = read.next() else { break };
        let is_aligned = match block {
            ReadBlock::Whole(e) => compare_block(w, c, *e, a),
            ReadBlock::Start(e, lines) => compare_block_lines(w, c, (*e, Some(lines)), a),
            ReadBlock::Leaf(owner, nodes) => {
                let is_leaf = matches!(kind(a), NodeKind::Paragraph | NodeKind::DefinitionTerm);
                if is_leaf {
                    compare_leaf_content(w, c, *owner, (nodes, Some(nodes)), a);
                } else {
                    escape_line_start(w, c, nodes, 0, *owner);
                }
                is_leaf
            }
            ReadBlock::Container(node, inner) => {
                let is_same = kind(a) == kind(*node);
                if is_same {
                    let body = c.body.inside(kind(a));
                    let outer = std::mem::replace(&mut c.body, body);
                    compare_read(w, c, inner, children(a));
                    c.body = outer;
                }
                is_same
            }
            ReadBlock::List(entries) => {
                let is_same = kind(a) == NodeKind::DefinitionList;
                if is_same {
                    compare_read(w, c, entries, children(a));
                }
                is_same
            }
        };
        if !is_aligned {
            c.misaligned = true;
            return;
        }
        if let ReadBlock::Whole(e) = block {
            let further = raw_text::further_paragraphs(*e);
            read.by_ref().take(further).for_each(drop);
            split += further;
        }
    }
    c.misaligned |= blocks.len() + split != as_.len() + skipped;
}

/// The counts of what a check asks for, taken before a comparison.
pub(super) struct Asked {
    pub(super) losses: usize,
    escapes: usize,
    forms: usize,
    trials: usize,
    constructs: usize,
}

impl Asked {
    pub(super) fn of(c: &Check<'_>) -> Self {
        Self {
            losses: c.losses.len(),
            escapes: c.escapes.len(),
            forms: c.forms.len(),
            trials: c.trials.len(),
            constructs: c.constructs.len(),
        }
    }
}

/// Takes back what a comparison since `before` asked of the nodes that stand for a marker, which is lost already.
pub(super) fn drop_stand_ins(c: &mut Check<'_>, stand_ins: &AddrSet<usize>, before: &Asked) {
    if stand_ins.is_empty() {
        return;
    }
    let is_made = |node: V<'_>| stand_ins.contains(&id(node));
    retain_from(&mut c.losses, before.losses, |(node, _)| !is_made(*node));
    retain_from(&mut c.forms, before.forms, |node| !is_made(*node));
    retain_from(&mut c.trials, before.trials, |(node, _)| !is_made(*node));
    retain_from(&mut c.constructs, before.constructs, |(node, _)| {
        !is_made(*node)
    });
    c.take_escapes_from(before.escapes, |node, _| is_made(node));
}

fn retain_from<T>(items: &mut Vec<T>, from: usize, keep: impl FnMut(&T) -> bool) {
    let mut added = items.split_off(from.min(items.len()));
    added.retain(keep);
    items.append(&mut added);
}
