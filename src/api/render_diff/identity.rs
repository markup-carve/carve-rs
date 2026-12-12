//! Stable identities for copies of positionless diff fragments.

use super::{Error, Tree};
use crate::ast::owned::{ExtensionSlots, Node, Pos};

/// A copied positionless tree needs an occurrence identity that survives a fragment copy.
pub(super) fn stable_fragment_positions(mut tree: Tree) -> Result<(Tree, bool), Error> {
    let children = &tree.document().children;
    if !children.iter().any(|node| has_numbered(node, 1))
        || !children.iter().any(|node| missing_position(node, 1))
    {
        return Ok((tree, false));
    }
    tree.document.with_mut(|document| {
        let mut next = 0;
        for node in &mut document.children {
            highest_offset(node, &mut next, 1);
        }
        for node in &mut document.children {
            assign_missing_positions(node, &mut next, 1);
        }
    });
    tree.json = std::sync::OnceLock::new();
    Ok((tree, true))
}

fn has_numbered(node: &Node, depth: usize) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    if matches!(node, Node::CaptionNumber(_))
        || matches!(node, Node::Math(math) if math.display && math.number_prefix.is_some())
    {
        return true;
    }
    let mut found = false;
    node.for_each_child(&mut |child| {
        if !found {
            found = has_numbered(child, depth + 1);
        }
    });
    found
        || extension_slots(node).is_some_and(|slots| {
            slots.0.iter().any(|slot| {
                slot.nodes
                    .iter()
                    .any(|child| has_numbered(child, depth + 1))
            })
        })
}

fn missing_position(node: &Node, depth: usize) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    if node.pos().is_none() {
        return true;
    }
    let mut missing = false;
    node.for_each_child(&mut |child| {
        if !missing {
            missing = missing_position(child, depth + 1);
        }
    });
    if let Some(slots) = extension_slots(node) {
        for child in slots.0.iter().flat_map(|slot| slot.nodes.iter()) {
            if missing_position(child, depth + 1) {
                return true;
            }
        }
    }
    missing
}

fn extension_slots(node: &Node) -> Option<&ExtensionSlots> {
    match node {
        Node::BlockExtension(ext) => ext.slots.as_ref(),
        Node::InlineExtension(ext) => ext.slots.as_ref(),
        _ => None,
    }
}

fn extension_slots_mut(node: &mut Node) -> Option<&mut ExtensionSlots> {
    match node {
        Node::BlockExtension(ext) => ext.slots.as_mut(),
        Node::InlineExtension(ext) => ext.slots.as_mut(),
        _ => None,
    }
}

fn highest_offset(node: &Node, next: &mut u32, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    if let Some(pos) = node.pos() {
        *next = (*next).max(pos.end_offset).max(pos.start_offset);
    }
    node.for_each_child(&mut |child| highest_offset(child, next, depth + 1));
    if let Some(slots) = extension_slots(node) {
        for child in slots.0.iter().flat_map(|slot| slot.nodes.iter()) {
            highest_offset(child, next, depth + 1);
        }
    }
}

fn assign_missing_positions(node: &mut Node, next: &mut u32, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    if let Some(slot) = node.pos_slot()
        && slot.is_none()
        && let Some(offset) = next.checked_add(1)
    {
        *next = offset;
        *slot = Some(Pos {
            start_line: crate::resolve::fragment::INTERNAL_LINE,
            end_line: crate::resolve::fragment::INTERNAL_LINE,
            start_column: 0,
            end_column: 0,
            start_offset: offset,
            end_offset: offset,
            file: None,
        });
    }
    node.for_each_child_mut(&mut |child| assign_missing_positions(child, next, depth + 1));
    if let Some(slots) = extension_slots_mut(node) {
        for child in slots.0.iter_mut().flat_map(|slot| slot.nodes.iter_mut()) {
            assign_missing_positions(child, next, depth + 1);
        }
    }
}
