//! C2-W-088: finds the texts the plain fallback escapes. Each block is written and read alone: beside the others, a block
//! that splits or swallows the next one would make them look changed too.

use super::super::node::{self, N, children, for_each_slot, is_inline_parent, kind};
use super::super::repair::{SavedGroup, refuse_repair};
use super::super::state::Writer;
use super::super::{Round, blocks, group_source, line_end_crs, reads_back, reset_lines};
use super::fits_budget;
use super::plain::texts_below;
use crate::ast::NodeKind;
use crate::view::{Arr, V};

#[path = "stage_b_lone_place.rs"]
mod place;
use place::{Block, in_container, read_in, without_blocks};

/// How [`failing_texts`] reads a group.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    /// Whether the group starts the document.
    pub first: bool,
    /// Whether lines of the group end with a CR, which no spelling keeps (C2-W-016).
    pub line_ends: bool,
    /// Whether each table cell is read in a table of its own.
    pub cells: bool,
}

struct Lone<'t, 'r, 's> {
    group: Arr<'t>,
    how: Reading,
    round: &'r Round<'s>,
    /// The blocks still to read.
    blocks: Vec<Block<'t>>,
    texts: Vec<N<'t>>,
}

/// The texts of each leaf block, table cell, title and caption of the group that does not read back. `None` where the
/// work budget is spent, which is reported.
pub(super) fn failing_texts<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    how: Reading,
    round: &Round<'_>,
) -> Option<Vec<N<'t>>> {
    let losses = w.sp.losses.len();
    let saved = SavedGroup::new(w, group);
    let top = |node| Block {
        node,
        parent: None,
        at: 0,
    };
    let mut lone = Lone {
        group,
        how,
        round,
        blocks: group.iter().map(top).collect(),
        texts: Vec::new(),
    };
    let read = lone.read_all(w);
    let texts = lone.texts;
    saved.restore(w, losses, group);
    if read.is_none()
        && let Some(node) = group.first()
    {
        refuse_repair(w, node);
    }
    read.map(|()| texts)
}

impl<'t> Lone<'t, '_, '_> {
    fn read_all(&mut self, w: &mut Writer<'t>) -> Option<()> {
        while let Some(block) = self.blocks.pop() {
            let is_table = kind(block.node) == NodeKind::Table;
            let is_alone = is_container(block.node) || (self.how.cells && is_table);
            if is_alone {
                self.push_inside(w, block);
            }
            if !is_alone || has_own_text(block.node) {
                self.read(w, block, without_blocks(w.pool, block.node, is_alone))?;
            }
        }
        Some(())
    }

    fn push_inside(&mut self, w: &Writer<'t>, block: Block<'t>) {
        let nodes = if kind(block.node) == NodeKind::Table {
            filled_cells(block.node)
        } else {
            children(block.node).iter().collect()
        };
        let parent = Some(&*w.pool.alloc(block));
        let inside = nodes.into_iter().enumerate();
        self.blocks
            .extend(inside.map(|(at, node)| Block { node, parent, at }));
    }

    /// `None` where the budget is spent.
    fn read(&mut self, w: &mut Writer<'t>, block: Block<'t>, node: N<'t>) -> Option<()> {
        let tree = in_container(w.pool, node, block);
        reset_lines(w);
        let slot = Arr::Views(w.pool.slice(std::iter::once(tree)));
        blocks::write_blocks(w, slot, "", 0, false);
        let is_first = self
            .group
            .first()
            .is_some_and(|head| node::id(head) == node::id(tree));
        let starts = self.how.first && is_first;
        let source = group_source(w, starts);
        // The sole block of a group was read with it, and that parse is not charged again.
        let is_known = is_first && self.group.len() == 1 && self.round.reads.get(&source).is_some();
        if !is_known && !fits_budget(w, starts) {
            return None;
        }
        let spent = (w.parses, w.work_chars);
        self.round.read(w, source, |w, _, parsed| {
            let read = read_in(node, tree, children(parsed));
            let line_ends = self.how.line_ends;
            let reads = |read| {
                reads_back(w, node, read) || (line_ends && line_end_crs::nodes_equal(node, read))
            };
            if !read.is_some_and(reads) {
                self.add_failing(w, node, read);
            }
        });
        if is_known {
            (w.parses, w.work_chars) = spent;
        }
        Some(())
    }

    /// Adds the texts of the changed slots of a block read alone. The blocks inside it are read alone themselves.
    fn add_failing(&mut self, w: &Writer<'_>, node: N<'t>, read: Option<V<'_>>) {
        let mut pending = vec![(node, read)];
        while let Some((node, read)) = pending.pop() {
            let mut slots = Vec::new();
            if let Some(read) = read.filter(|read| kind(*read) == kind(node)) {
                for_each_slot(read, false, &mut |slot, path, _| {
                    slots.push((path.to_string(), slot));
                });
            }
            let inline = is_inline_parent(node);
            for_each_slot(node, false, &mut |slot, path, _| {
                let found = slots.iter().find(|(name, _)| name == path).map(|s| s.1);
                let content = path == "children";
                if content && is_block_parent(node) {
                    return;
                }
                if let Some(found) = found.filter(|_| content && !inline) {
                    let places = slot.iter().enumerate();
                    pending.extend(places.map(|(at, node)| (node, found.get(at))));
                } else if !found.is_some_and(|found| {
                    let inline = (content && inline) || path == "title";
                    slot_equal(w, (slot, found), inline, self.how.line_ends)
                }) {
                    texts_below(slot, &mut self.texts);
                }
            });
        }
    }
}

fn is_block_parent(node: N<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Admonition
            | NodeKind::BlockExtension
            | NodeKind::BlockQuote
            | NodeKind::Caption
            | NodeKind::DefinitionDescription
            | NodeKind::Directive
            | NodeKind::Div
            | NodeKind::FigureGroup
            | NodeKind::Footnote
            | NodeKind::ListItem
            | NodeKind::Section
    )
}

fn is_container(node: N<'_>) -> bool {
    is_block_parent(node)
        || matches!(
            kind(node),
            NodeKind::List | NodeKind::DefinitionList | NodeKind::LineBlock
        )
}

/// Whether a container has a title or caption, which can fail beside its blocks.
fn has_own_text(node: N<'_>) -> bool {
    let mut own = false;
    for_each_slot(node, false, &mut |_, path, _| {
        own |= !matches!(path, "children" | "columns");
    });
    own
}

/// The cells of `table` that hold content.
fn filled_cells(table: N<'_>) -> Vec<N<'_>> {
    children(table)
        .iter()
        .flat_map(children)
        .flat_map(children)
        .filter(|cell| kind(*cell) == NodeKind::TableCell && !children(*cell).is_empty())
        .collect()
}

/// Whether `slot` reads back as `read`, but for the CRs that its line ends lose (C2-W-016).
fn slot_equal(
    w: &Writer<'_>,
    (slot, read): (Arr<'_>, Arr<'_>),
    inline: bool,
    line_ends: bool,
) -> bool {
    let same = if w.sp.lost.is_empty() {
        node::lists_equal(slot, read)
    } else {
        node::written_lists_equal(slot, read, w.unmarked)
    };
    same || (slot.len() == read.len()
        && slot
            .iter()
            .zip(read)
            .all(|(node, read)| reads_back(w, node, read)))
        || (line_ends && line_end_crs::equal_without(slot, read, inline))
}
