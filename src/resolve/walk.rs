//! Depth-first walks of the expanded view. A pending slice represents the
//! unvisited siblings in one slot, independent of the number of open wrappers.
use super::{order, view};
use crate::ast::{Node, SlotMut};

pub(crate) struct Slots<'r, 'a, C> {
    pending: Vec<(&'r [Node<'a>], C)>,
}

impl<'r, 'a, C: Copy> Slots<'r, 'a, C> {
    pub(crate) fn new(nodes: &'r [Node<'a>], ctx: C) -> Self {
        let mut walk = Self {
            pending: Vec::new(),
        };
        walk.push(nodes, ctx);
        walk
    }

    pub(crate) fn push(&mut self, nodes: &'r [Node<'a>], ctx: C) {
        if !nodes.is_empty() {
            self.pending.push((nodes, ctx));
        }
    }

    pub(crate) fn next(&mut self) -> Option<(&'r Node<'a>, C)> {
        let (nodes, ctx) = self.pending.last_mut()?;
        let (node, tail) = nodes.split_first()?;
        let place = *ctx;
        if tail.is_empty() {
            self.pending.pop();
        } else {
            *nodes = tail;
        }
        Some((node, place))
    }

    pub(crate) fn descend(&mut self, n: &'r Node<'a>, ctx: C) {
        if matches!(n, Node::BlockExtension(_) | Node::InlineExtension(_)) {
            for slot in view::rendered_slots(n).iter().rev() {
                self.push(slot.nodes, ctx);
            }
        }
        self.structural(n, ctx);
    }

    /// The lists of [`order::slot_lists`], without the named slots of an extension.
    pub(crate) fn structural(&mut self, n: &'r Node<'a>, ctx: C) {
        for part in order::slot_lists(n).into_iter().rev() {
            self.push(part, ctx);
        }
    }

    /// Only numbering follows the renderer's title-first order within slots.
    pub(super) fn descend_ordered(&mut self, n: &'r Node<'a>, ctx: C) {
        if !n.has_other_slots() {
            if let Some(children) = n.children()
                && !matches!(children, [Node::Text(t)] if t.attrs.is_none())
            {
                self.push(children, ctx);
            }
            return;
        }
        if !matches!(n, Node::BlockExtension(e) if matches!(e.name, "carve.details" | "carve.spoilerBlock" | "carve.tab" | "carve.tocPlacement"))
        {
            self.descend(n, ctx);
            return;
        }
        let slots = view::rendered_slots(n);
        for slot in slots.iter().rev() {
            if slot.name != "title" {
                self.push(slot.nodes, ctx);
            }
        }
        if let Some(title) = slots.iter().find(|slot| slot.name == "title") {
            self.push(title.nodes, ctx);
        }
        self.structural(n, ctx);
    }
}

#[derive(Default)]
struct SlotsMut<'r, 'a> {
    clear: bool,
    pending: Vec<&'r mut [Node<'a>]>,
}

impl<'r, 'a> SlotsMut<'r, 'a> {
    fn schedule(&mut self, n: &'r mut Node<'a>) {
        // The clear pass must also erase results copied into inactive slots.
        // Applying computed results still uses the selected view.
        let rendered = self.clear
            || (matches!(n, Node::BlockExtension(_) | Node::InlineExtension(_))
                && !view::rendered_slots(n).is_empty())
            || matches!(n, Node::BlockExtension(x) if !view::degraded_caption(x).is_empty());
        let slots = match n {
            Node::BlockExtension(e) => {
                self.pending.push(&mut *e.children);
                self.pending.push(&mut *e.fallback);
                e.slots.as_deref_mut()
            }
            Node::InlineExtension(e) => {
                self.pending.push(&mut *e.children);
                if let Some(fallback) = e.fallback.as_deref_mut() {
                    self.pending.push(fallback);
                }
                e.slots.as_deref_mut()
            }
            _ => {
                n.for_each_slot_mut(&mut |slot| match slot {
                    SlotMut::List(list) => self.pending.push(&mut **list),
                    SlotMut::One(node) => self.pending.push(std::slice::from_mut(node)),
                    SlotMut::Json(..) => {}
                });
                return;
            }
        };
        if rendered && let Some(slots) = slots {
            self.pending
                .extend(slots.iter_mut().map(|slot| &mut *slot.nodes));
        }
    }
}

/// Apply results to structural children first, then rendered extension slots.
/// The generated slot visitor lends each disjoint field for the walk's lifetime.
pub(crate) fn visit_mut<'a>(
    nodes: &mut [Node<'a>],
    clear: bool,
    mut visit: impl FnMut(&mut Node<'a>) -> bool,
) {
    let mut walk = SlotsMut {
        clear,
        ..SlotsMut::default()
    };
    let mut rest = nodes;
    loop {
        while let Some((n, tail)) = rest.split_first_mut() {
            rest = tail;
            if !visit(n) {
                continue;
            }
            if !n.has_other_slots() {
                if let Some(children) = n.children_mut() {
                    if !rest.is_empty() {
                        walk.pending.push(rest);
                    }
                    rest = children;
                }
                continue;
            }
            let start = walk.pending.len();
            walk.schedule(n);
            if walk.pending.len() > start {
                if !rest.is_empty() {
                    walk.pending.push(rest);
                }
                if let Some(items) = walk.pending.get_mut(start..) {
                    items.reverse();
                }
                rest = walk.pending.pop().unwrap_or_default();
            }
        }
        let Some(tail) = walk.pending.pop() else {
            break;
        };
        rest = tail;
    }
}

/// The nodes of the tree the order-free results read (an authored id,
/// references, tables), in document order.
pub(crate) fn every_node<'r, 'a>(
    nodes: &'r [Node<'a>],
    out: &mut Vec<&'r Node<'a>>,
    _depth: usize,
) {
    out.extend(nodes_where(nodes, super::gathered));
}

/// The nodes of the tree that `keep` takes, in document order.
pub(crate) fn nodes_where<'r, 'a>(
    nodes: &'r [Node<'a>],
    keep: impl Fn(&Node<'a>) -> bool,
) -> Vec<&'r Node<'a>> {
    let mut out = Vec::new();
    let mut walk = Slots::new(nodes, ());
    while let Some((n, ())) = walk.next() {
        if keep(n) {
            out.push(n);
        }
        if let Node::Table(t) = n {
            walk.push(t.columns, ());
        }
        walk.descend(n, ());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Node, order::Order};
    use crate::resolve::WALK_CAP;

    fn quotes<'a>(
        arena: &'a crate::Arena,
        mut children: &'a mut [Node<'a>],
        count: usize,
    ) -> &'a mut [Node<'a>] {
        // Includes can put several files' block containers on a single path.
        for level in 0..count {
            if level > 0 && level % 175 == 0 {
                let include = Node::Include(arena.alloc(crate::ast::Include {
                    children: Some(children),
                    ..Default::default()
                }));
                children = arena.fill(std::iter::once(include));
            }
            let quote = Node::BlockQuote(arena.alloc(crate::ast::BlockQuote {
                children,
                ..Default::default()
            }));
            children = arena.fill(std::iter::once(quote));
        }
        children
    }

    #[test]
    fn a_block_skipped_by_the_renderer_cannot_number_a_note()
    -> Result<(), Box<dyn std::error::Error>> {
        let arena = crate::Arena::new();
        let mut doc = crate::parse_in("X^[deep]\n", &arena)?;
        doc.children = quotes(&arena, doc.children, WALK_CAP + 2);
        assert!(Order::build(&doc).notes.is_empty());
        Ok(())
    }

    #[test]
    fn table_captions_keep_the_table_level_for_nested_blocks()
    -> Result<(), Box<dyn std::error::Error>> {
        for (depth, expected) in [(WALK_CAP - 1, 1), (WALK_CAP, 0)] {
            let arena = crate::Arena::new();
            let mut doc = crate::parse_in("X^[deep]\n", &arena)?;
            let caption = Node::Caption(arena.alloc(crate::ast::Caption {
                children: quotes(&arena, doc.children, 1),
                ..Default::default()
            }));
            let table = Node::Table(arena.alloc(crate::ast::Table {
                caption: Some(arena.alloc(caption)),
                ..Default::default()
            }));
            doc.children = quotes(&arena, arena.fill(std::iter::once(table)), depth);
            assert_eq!(Order::build(&doc).notes.len(), expected);
        }
        Ok(())
    }

    #[test]
    fn note_bodies_start_at_level_one() -> Result<(), Box<dyn std::error::Error>> {
        for (depth, expected) in [(WALK_CAP, 2), (WALK_CAP + 1, 1)] {
            let arena = crate::Arena::new();
            let doc = crate::parse_in("X[^a]\n\n[^a]: Z^[deep]\n", &arena)?;
            let Some(Node::Footnote(note)) = doc.children.last_mut() else {
                return Err(std::io::Error::other("expected footnote").into());
            };
            note.children = quotes(&arena, std::mem::take(&mut note.children), depth);
            assert_eq!(Order::build(&doc).notes.len(), expected);
        }
        Ok(())
    }
}
