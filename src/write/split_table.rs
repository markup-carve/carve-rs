//! C2-W-088: a comment in front of the first row of a table reads back in front of the table. The comparison takes the
//! two apart as well, so that the cells and the caption are still compared.

use super::super::Pool;
use super::super::node::{N, children, descendants, has, id, kind, s, text};
use super::super::state::{Writer, lose};
use super::{ReadBlock, ReadForm};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, Frame, V};

/// Whether the source holds a comment in front of `node` that the tree has in it.
pub(in crate::write) fn is_split_table(w: &Writer<'_>, node: N<'_>) -> bool {
    w.sources.split_tables.contains(&id(node))
}

fn is_row(node: N<'_>) -> bool {
    kind(node) == NodeKind::TableRow
}

/// The group of the first row of `table` and the place of the row in it.
fn first_row(table: N<'_>) -> Option<(usize, usize)> {
    let mut groups = children(table).iter().enumerate();
    groups.find_map(|(at, group)| Some((at, children(group).iter().position(is_row)?)))
}

/// The comments of `table` in front of its first row.
pub(in crate::write) fn comments_in_front(table: N<'_>) -> impl Iterator<Item = N<'_>> {
    let mut nodes = children(table)
        .iter()
        .flat_map(|group| std::iter::once(group).chain(children(group)));
    std::iter::from_fn(move || nodes.next().filter(|node| !is_row(*node)))
        .filter(|node| kind(*node) == NodeKind::Comment)
}

/// The comments of `table` in front of its first row and the table without them.
pub(super) fn read<'t>(pool: &'t Pool, table: N<'t>) -> ReadForm<'t> {
    let Some((at, row)) = first_row(table) else {
        return ReadForm::default();
    };
    let framed = |node, children: Vec<N<'t>>| {
        let children = pool.slice(children.into_iter());
        V::Frame(pool.alloc(Frame { node, children }))
    };
    // A group without rows stays: the keys of the table count it.
    let mut held = Vec::new();
    for (place, group) in children(table).iter().enumerate() {
        let entries = children(group);
        let start = if place < at { entries.len() } else { row };
        if place > at || start == 0 && kind(group) != NodeKind::Comment {
            held.push(group);
        } else if kind(group) != NodeKind::Comment {
            held.push(framed(group, entries.from(start).iter().collect()));
        }
    }
    let comments = comments_in_front(table).map(ReadBlock::Whole);
    ReadForm {
        stand_ins: comments_in_front(table).map(id).collect(),
        blocks: Some(
            comments
                .chain([ReadBlock::Whole(framed(table, held))])
                .collect(),
        ),
        ..ReadForm::default()
    }
}

/// C2-W-117, C2-W-124: the tables of `group` whose comments the source holds in front of them. The losses of the group
/// start at `reported`. A table that loses nothing else is reported itself. Beside another loss, which does not explain
/// them, each of these comments is.
pub(in crate::write) fn report_split_tables(w: &mut Writer<'_>, group: Arr<'_>, reported: usize) {
    let losses = w.sp.losses.get(reported..).unwrap_or_default();
    // C2-W-133: nothing is checked where a parse was refused.
    if losses.iter().any(|loss| loss.code == "writer-refused") {
        return;
    }
    let mut nodes: Vec<_> = group.iter().collect();
    group.iter().for_each(|node| descendants(node, &mut nodes));
    nodes.retain(|node| is_split_table(w, *node));
    if nodes.is_empty() {
        return;
    }
    let comments: AddrSet<usize> = nodes
        .iter()
        .copied()
        .flat_map(comments_in_front)
        .map(id)
        .collect();
    let mut lost = Vec::new();
    for &table in &nodes {
        if loses_more(w, table, &comments) {
            lost.extend(comments_in_front(table));
        } else {
            // The writer still writes the content of the table.
            w.read_forms.unread.insert(id(table));
            lost.push(table);
        }
    }
    let tables: AddrSet<usize> = nodes.into_iter().map(id).collect();
    for loss in w.sp.losses.split_off(reported) {
        #[cfg(test)]
        crate::write::LOSSES_READ.with(|read| read.set(read.get() + 1));
        let is_replaced =
            |node| comments.contains(&node) || (loss.step.is_none() && tables.contains(&node));
        if !loss.node.is_some_and(is_replaced) {
            w.sp.losses.push(loss);
        }
    }
    for node in tables.iter().chain(&comments) {
        w.sp.lost.remove_place(*node, None);
    }
    for node in lost {
        lose(w, node, None);
    }
}

/// Whether `comment` holds more than a line comment does, also where the comparison ended in front of it.
fn is_no_line_comment(comment: N<'_>) -> bool {
    let mut fields = ["attrs", "lang", "dir"].iter();
    fields.any(|field| has(comment, field))
        || s(comment, "form").is_some_and(|form| form != "line")
        || text(comment).ends_with('\r')
}

/// Whether `table` loses more than its comments: a field of its own or of one of the `comments`, or anything in its other
/// nodes.
fn loses_more(w: &Writer<'_>, table: N<'_>, comments: &AddrSet<usize>) -> bool {
    let mut nodes = Vec::new();
    descendants(table, &mut nodes);
    w.sp.lost.holds_field(id(table))
        || w.sp.lost_keys.contains_key(&id(table))
        || nodes.into_iter().any(|node| {
            if comments.contains(&id(node)) {
                let is_changed = matches!(w.sources.unread.get(&id(node)), Some(Some(_)));
                is_changed || is_no_line_comment(node) || w.sp.lost.holds_field(id(node))
            } else {
                w.is_lost(node) || w.sources.unread.contains_key(&id(node))
            }
        })
}
