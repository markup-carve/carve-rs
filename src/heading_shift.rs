//! `headingShift` (C2-H-208, C2-H-209): the core step that moves every
//! heading of a render view, those in extension slots too, down by N, before the first document transform.
//! The writers report the first level the shift raised above 6.

use crate::ast::{Node, Pos, owned};

/// The loss of a shift that raises a heading above level 6.
pub const ABOVE_6: &str = "heading-shift-above-6";

/// Adds `shift` to every heading level, at every depth.
pub(crate) fn apply(nodes: &mut [Node<'_>], shift: u8) -> Found {
    if shift == 0 {
        return None;
    }
    let mut first = None;
    for n in nodes.iter_mut() {
        walk(n, i64::from(shift), &mut first);
    }
    first
}

fn walk(n: &mut Node<'_>, by: i64, first: &mut Found) {
    if let Node::Heading(h) = n {
        h.level = h.level.saturating_add(by);
        if first.is_none() && h.level > 6 {
            *first = Some((h.pos, None));
        }
        return;
    }
    n.for_each_child_mut(&mut |c| walk(c, by, first));
    let slots = match n {
        Node::BlockExtension(e) => e.slots.as_deref_mut(),
        Node::InlineExtension(e) => e.slots.as_deref_mut(),
        _ => None,
    };
    for slot in slots.unwrap_or_default() {
        slot.nodes.iter_mut().for_each(|c| walk(c, by, first));
    }
}

/// The first heading above level 6 in document order, the loss a set shift
/// reports once (C2-H-208, C2-H-209): its position and `file_of` it.
pub(crate) fn first_above_6(nodes: &[Node<'_>], file_of: &dyn Fn(&Pos) -> Option<String>) -> Found {
    let mut found = None;
    for n in nodes {
        find(n, file_of, &mut found);
        if found.is_some() {
            break;
        }
    }
    found
}

pub(crate) type Found = Option<(Option<Pos>, Option<String>)>;

fn find(n: &Node<'_>, file_of: &dyn Fn(&Pos) -> Option<String>, found: &mut Found) {
    if found.is_some() {
        return;
    }
    if let Node::Heading(h) = n {
        if h.level > 6 {
            *found = Some((h.pos, h.pos.as_ref().and_then(file_of)));
        }
        return;
    }
    n.for_each_child(&mut |c| find(c, file_of, found));
    let slots = match n {
        Node::BlockExtension(e) => e.slots.as_deref(),
        Node::InlineExtension(e) => e.slots.as_deref(),
        _ => None,
    };
    for slot in slots.unwrap_or_default() {
        slot.nodes.iter().for_each(|c| find(c, file_of, found));
    }
}

/// [`apply`] on an owned tree, the view the transforms of a host receive.
pub(crate) fn apply_owned(nodes: &mut [owned::Node], shift: u8) -> Found {
    if shift == 0 {
        return None;
    }
    let mut first = None;
    for n in nodes.iter_mut() {
        walk_owned(n, i64::from(shift), &mut first);
    }
    first
}

fn walk_owned(n: &mut owned::Node, by: i64, first: &mut Found) {
    if let owned::Node::Heading(h) = n {
        h.level = h.level.saturating_add(by);
        if first.is_none() && h.level > 6 {
            let file = h.pos.as_ref().and_then(|pos| pos.file.as_ref());
            *first = Some((
                h.pos.as_ref().map(owned::Pos::range),
                file.map(ToString::to_string),
            ));
        }
        return;
    }
    n.for_each_child_mut(&mut |c| walk_owned(c, by, first));
    let slots = match n {
        owned::Node::BlockExtension(e) => e.slots.as_mut(),
        owned::Node::InlineExtension(e) => e.slots.as_mut(),
        _ => None,
    };
    for slot in slots.into_iter().flat_map(owned::ExtensionSlots::iter_mut) {
        slot.nodes.iter_mut().for_each(|c| walk_owned(c, by, first));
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
