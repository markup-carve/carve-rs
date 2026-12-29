//! `headingShift` (C2-H-208, C2-H-209): the core step that moves every
//! heading of a render view, those in extension slots too, down by N, before the first document transform.
//! The writers report the first level the shift raised above 6.

use crate::ast::{Node, Pos, SlotMut, owned};
use crate::resolve::{view, walk::Slots};

/// The loss of a shift that raises a heading above level 6.
pub const ABOVE_6: &str = "heading-shift-above-6";

/// Adds `shift` to every heading level, at every depth.
pub(crate) fn apply(nodes: &mut [Node<'_>], shift: u8) -> Found {
    if shift == 0 {
        return None;
    }
    let mut first = None;
    let mut open = vec![nodes.iter_mut()];
    while let Some(rest) = open.last_mut() {
        match rest.next() {
            Some(Node::Heading(h)) => {
                h.level = h.level.saturating_add(i64::from(shift));
                if first.is_none() && h.level > 6 {
                    first = Some((h.pos, None));
                }
            }
            Some(n) => {
                let at = open.len();
                lists(n, &mut |list| open.push(list.iter_mut()));
                reverse_from(&mut open, at);
            }
            None => {
                open.pop();
            }
        }
    }
    first
}

/// The lists of a node, the slots of an extension last.
fn lists<'r, 'a>(n: &'r mut Node<'a>, f: &mut dyn FnMut(&'r mut [Node<'a>])) {
    let slots = match n {
        Node::BlockExtension(e) => {
            f(e.children);
            f(e.fallback);
            e.slots.as_deref_mut()
        }
        Node::InlineExtension(e) => {
            f(e.children);
            f(e.fallback.as_deref_mut().unwrap_or_default());
            e.slots.as_deref_mut()
        }
        _ => {
            n.for_each_slot_mut(&mut |slot| match slot {
                SlotMut::List(list) => f(list),
                SlotMut::One(node) => f(std::slice::from_mut(node)),
                SlotMut::Json(..) => {}
            });
            return;
        }
    };
    for slot in slots.unwrap_or_default() {
        f(slot.nodes);
    }
}

/// Puts the lists from `at` on so that the first of them is walked first.
fn reverse_from<T>(open: &mut [T], at: usize) {
    if let Some(lists) = open.get_mut(at..) {
        lists.reverse();
    }
}

/// The first heading above level 6 of the rendered view in document order, the
/// loss a set shift reports once (C2-H-208, C2-H-209): its position and `file_of` it.
pub(crate) fn first_above_6(nodes: &[Node<'_>], file_of: &dyn Fn(&Pos) -> Option<String>) -> Found {
    // C2-X-032: the side of an extension node that its renderer writes.
    let _view = view::scope();
    let mut walk = Slots::new(nodes, ());
    while let Some((n, ())) = walk.next() {
        if let Node::Heading(h) = n {
            if h.level > 6 {
                return Some((h.pos, h.pos.as_ref().and_then(file_of)));
            }
        } else {
            walk.descend(n, ());
        }
    }
    None
}

pub(crate) type Found = Option<(Option<Pos>, Option<String>)>;

/// [`apply`] on an owned tree, the view the transforms of a host receive.
pub(crate) fn apply_owned(nodes: &mut [owned::Node], shift: u8) -> Found {
    if shift == 0 {
        return None;
    }
    let mut first = None;
    let mut open = vec![nodes.iter_mut()];
    while let Some(rest) = open.last_mut() {
        match rest.next() {
            Some(owned::Node::Heading(h)) => {
                h.level = h.level.saturating_add(i64::from(shift));
                if first.is_none() && h.level > 6 {
                    let file = h.pos.as_ref().and_then(|pos| pos.file.as_ref());
                    first = Some((
                        h.pos.as_ref().map(owned::Pos::range),
                        file.map(ToString::to_string),
                    ));
                }
            }
            Some(n) => {
                let at = open.len();
                lists_owned(n, &mut |list| open.push(list.iter_mut()));
                reverse_from(&mut open, at);
            }
            None => {
                open.pop();
            }
        }
    }
    first
}

/// [`lists`] of an owned node.
fn lists_owned<'r>(n: &'r mut owned::Node, f: &mut dyn FnMut(&'r mut [owned::Node])) {
    let slots = match n {
        owned::Node::BlockExtension(e) => {
            f(&mut e.children);
            f(&mut e.fallback);
            e.slots.as_mut()
        }
        owned::Node::InlineExtension(e) => {
            f(&mut e.children);
            f(e.fallback.as_deref_mut().unwrap_or_default());
            e.slots.as_mut()
        }
        _ => {
            n.lend_slots_mut(&mut |slot| match slot {
                owned::SlotMut::List(list) => f(list),
                owned::SlotMut::One(node) => f(std::slice::from_mut(node)),
                _ => {}
            });
            return;
        }
    };
    for slot in slots.into_iter().flat_map(owned::ExtensionSlots::iter_mut) {
        f(&mut slot.nodes);
    }
}

/// The catalog wording of C2-H-208, independent of a later transform's final HTML.
pub(crate) fn message(shift: u8) -> String {
    format!("The heading shift of {shift} raises a heading above level 6.")
}

/// A known shift result, including a known absence, for a view with later transforms.
pub(crate) fn shifted_fact(found: Found, shift: u8, has_transforms: bool) -> Option<Found> {
    (shift != 0 && has_transforms).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::{Node, apply, apply_owned};
    use crate::{Arena, RenderOptions};

    /// Both walks shift every heading and name the first above level 6 in tree order.
    #[test]
    fn both_walks_find_the_first_heading_above_6() {
        let source = "::: note \"T\"\n> ===== A\n>\n> - ====== B\n:::\n\n====== C\n";
        let arena = Arena::for_input(source);
        let parsed = crate::parse_resolved_in(source, &RenderOptions::default(), &arena);
        assert!(parsed.is_ok());
        let Ok(mut doc) = parsed else { return };
        let mut owned = doc.owned();
        let first = apply(doc.children, 1);
        assert_eq!(first, apply_owned(&mut owned.children, 1));
        assert_eq!(doc.owned(), owned);
        let start = first
            .and_then(|(pos, _)| pos)
            .map(|pos| pos.start_offset as usize);
        let line = start
            .and_then(|at| source.get(at..))
            .and_then(|rest| rest.lines().next());
        assert_eq!(line, Some("====== B"));
        assert_eq!(apply(doc.children, 0), None);
    }

    /// The heading in the fallback of an extension comes before the one in a slot.
    #[test]
    fn both_walks_read_the_fallback_before_the_slots() {
        let arena = Arena::new();
        let heading = |start_offset| {
            let pos = crate::ast::Pos {
                start_offset,
                ..Default::default()
            };
            arena.one(Node::Heading(arena.alloc(crate::ast::Heading {
                level: 6,
                pos: Some(pos),
                ..Default::default()
            })))
        };
        let slot = crate::ast::ExtensionSlot {
            name: "title",
            nodes: heading(1),
        };
        let extension = crate::ast::BlockExtension {
            fallback: heading(2),
            slots: Some(arena.slice(std::iter::once(slot))),
            ..Default::default()
        };
        let nodes = arena.one(Node::BlockExtension(arena.alloc(extension)));
        let mut owned: Vec<_> = nodes.iter().map(Node::owned).collect();
        for first in [apply(nodes, 1), apply_owned(&mut owned, 1)] {
            let start = first.and_then(|(pos, _)| pos).map(|pos| pos.start_offset);
            assert_eq!(start, Some(2));
        }
    }
}
