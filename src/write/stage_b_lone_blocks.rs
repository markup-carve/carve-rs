//! C2-W-088: finds the texts the plain fallback escapes. Each block is written and read alone: beside the others, a block
//! that splits or swallows the next one would make them look changed too.

use super::super::node::{self, N, children, for_each_slot, is_inline_parent, kind};
use super::super::repair::{SavedGroup, refuse_repair};
use super::super::state::Writer;
use super::super::{Round, blocks, group_source, line_end_crs, reset_lines, writer_equal};
use super::fits_budget;
use super::plain::texts_below;
use crate::ast::NodeKind;
use crate::view::{Arr, V};

/// Where a block is written and read alone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Document,
    /// For a block of any container: `[a]: /u!` is text there and a definition in the document (C2-B-081).
    Quote,
}

impl Place {
    fn write<'t>(self, w: &mut Writer<'t>, block: Arr<'t>) {
        reset_lines(w);
        if self == Self::Document {
            blocks::write_blocks(w, block, "", 0, false);
        } else {
            w.lead = Some("> ".to_string());
            blocks::write_blocks(w, block, "> ", 0, false);
        }
    }

    /// The blocks that `parsed` holds here, and whether it holds nothing beside them.
    fn read(self, parsed: Arr<'_>) -> (Arr<'_>, bool) {
        if self == Self::Document {
            return (parsed, true);
        }
        let quote = parsed
            .first()
            .filter(|node| kind(*node) == NodeKind::BlockQuote);
        (quote.map_or_else(Arr::empty, children), parsed.len() == 1)
    }
}

struct Lone<'t, 'r, 's> {
    /// The group and whether it starts the document.
    group: (Arr<'t>, bool),
    /// Whether the lines of the group end with a CR, which no spelling keeps (C2-W-016).
    line_ends: bool,
    round: &'r Round<'s>,
    /// The blocks still to read.
    blocks: Vec<(N<'t>, Place)>,
    texts: Vec<N<'t>>,
}

/// The texts of each leaf block, title and caption of the group that does not read back. `None` where the work budget
/// is spent, which is reported.
pub(super) fn failing_texts<'t>(
    w: &mut Writer<'t>,
    group: (Arr<'t>, bool),
    line_ends: bool,
    round: &Round<'_>,
) -> Option<Vec<N<'t>>> {
    let losses = w.sp.losses.len();
    let saved = SavedGroup::new(w, group.0);
    let mut lone = Lone {
        group,
        line_ends,
        round,
        blocks: group.0.iter().map(|node| (node, Place::Document)).collect(),
        texts: Vec::new(),
    };
    let read = lone.read_all(w);
    let texts = lone.texts;
    saved.restore(w, losses, group.0);
    if read.is_none()
        && let Some(node) = group.0.first()
    {
        refuse_repair(w, node);
    }
    read.map(|()| texts)
}

impl<'t> Lone<'t, '_, '_> {
    fn read_all(&mut self, w: &mut Writer<'t>) -> Option<()> {
        while let Some((node, place)) = self.blocks.pop() {
            if is_plain_container(node) {
                self.push_inside(children(node));
            } else {
                self.read(w, node, place)?;
            }
        }
        Some(())
    }

    fn push_inside(&mut self, nodes: Arr<'t>) {
        self.blocks
            .extend(nodes.iter().map(|node| (node, Place::Quote)));
    }

    /// `None` where the budget is spent.
    fn read(&mut self, w: &mut Writer<'t>, node: N<'t>, place: Place) -> Option<()> {
        let block = Arr::one(node)?;
        place.write(w, block);
        let (group, first) = self.group;
        let starts = first
            && place == Place::Document
            && group
                .first()
                .is_some_and(|head| node::id(head) == node::id(node));
        // The sole block of a group was read with it.
        let known = group.len() == 1 && place == Place::Document;
        if !known && !fits_budget(w, starts) {
            return None;
        }
        let source = group_source(w, starts);
        self.round.read(w, source, |w, _, parsed| {
            let (read, alone) = place.read(children(parsed));
            if !alone || !slot_equal(w, (block, read), false, self.line_ends) {
                self.add_failing(w, node, read.first());
            }
        });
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
                    self.push_inside(slot);
                } else if let Some(found) = found.filter(|_| content && !inline) {
                    let places = slot.iter().enumerate();
                    pending.extend(places.map(|(at, node)| (node, found.get(at))));
                } else if !found.is_some_and(|found| {
                    let inline = (content && inline) || path == "title";
                    slot_equal(w, (slot, found), inline, self.line_ends)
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

/// Whether only the blocks inside `node` can fail: a container without a title or caption.
fn is_plain_container(node: N<'_>) -> bool {
    let mut own = false;
    for_each_slot(node, false, &mut |_, path, _| own |= path != "children");
    !own && (is_block_parent(node) || kind(node) == NodeKind::List)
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
            .all(|(node, read)| writer_equal(w, node, read)))
        || (line_ends && line_end_crs::equal_without(slot, read, inline))
}
