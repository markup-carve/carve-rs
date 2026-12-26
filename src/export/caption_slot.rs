//! The caption of a claimed list table. Resolution reads the fallback of an extension (C2-X-032), which holds the rows
//! of the table and not its caption, so the caption stands in front of the fallback while the export resolves.

use super::note_labels::{NAME, is_claimed, slot};
use crate::Arena;
use crate::ast::{BlockExtension, Document, ExtensionSlot, Node, Paragraph};
use crate::hash::AddrSet;
use crate::include::{has_expanded, take};
use crate::resolve::WALK_CAP;
use crate::resolve::files::Files;
use crate::resolve::order::{Order, addr, slots};
use crate::resolve::walk::visit_mut;
use std::collections::HashMap;

/// Runs `resolve` with the captions in place, and puts each back into its slot.
pub(super) fn resolved_with<'a, T>(
    doc: &mut Document<'a>,
    arena: &'a Arena,
    resolve: impl FnOnce(&mut Document<'a>) -> T,
) -> T {
    let mut lent = AddrSet::default();
    if declares_list_table(doc) {
        visit_mut(doc.children, true, |node| {
            if let Node::BlockExtension(x) = node {
                lent.extend(lend(x, arena));
            }
            true
        });
    }
    let result = resolve(doc);
    if !lent.is_empty() {
        visit_mut(doc.children, true, |node| {
            if let Node::BlockExtension(x) = node {
                take_back(x, &lent);
            }
            true
        });
    }
    result
}

/// Whether the caption of a claimed list table holds a footnote reference.
pub(super) fn refers_to_note(doc: &Document<'_>) -> bool {
    let is_note = |node: &Node<'_>| matches!(node, Node::FootnoteRef(_));
    declares_list_table(doc)
        && any(doc.children, 1, &|node| {
            matches!(node, Node::BlockExtension(x)
                if is_claimed(x) && any(slot(x, "caption"), 1, &is_note))
        })
}

/// The headings that a resolution without the captions reaches, by address.
pub(super) fn reached_headings(doc: &Document<'_>) -> AddrSet<usize> {
    let files = has_expanded(doc.children).then(|| Files::build(doc, HashMap::new()));
    let order = Order::build_with(doc, files.as_ref());
    let nodes = order.visits.iter().map(|visit| visit.node);
    nodes
        .filter(|node| matches!(node, Node::Heading(_)))
        .map(addr)
        .collect()
}

/// Whether `test` holds for one of `nodes` or a node below them.
fn any(nodes: &[Node<'_>], depth: usize, test: &dyn Fn(&Node<'_>) -> bool) -> bool {
    depth <= WALK_CAP
        && nodes.iter().any(|node| {
            test(node) || slots(node).any(|child| any(std::slice::from_ref(child), depth + 1, test))
        })
}

/// C2-A-017: the root names each extension that a node of the tree uses.
fn declares_list_table(doc: &Document<'_>) -> bool {
    let declared = doc.extensions.and_then(|value| value.as_array());
    declared.is_some_and(|all| all.iter().any(|one| one["name"] == NAME))
}

/// Moves the caption into a paragraph in front of the fallback, and returns the address of the paragraph.
fn lend<'a>(x: &mut BlockExtension<'a>, arena: &'a Arena) -> Option<usize> {
    if !is_claimed(x) || slot(x, "caption").is_empty() || x.fallback.is_empty() {
        return None;
    }
    let caption = caption_mut(x)?;
    let children = std::mem::take(&mut caption.nodes);
    let paragraph = Node::Paragraph(arena.alloc(Paragraph {
        children,
        ..Paragraph::default()
    }));
    let at = paragraph.payload_addr();
    let mut fallback = vec![paragraph];
    fallback.extend(
        std::mem::take(&mut x.fallback)
            .iter_mut()
            .map(|node| take(node, arena)),
    );
    x.fallback = arena.nodes(&mut fallback);
    Some(at)
}

fn take_back(x: &mut BlockExtension<'_>, lent: &AddrSet<usize>) {
    if !x
        .fallback
        .first()
        .is_some_and(|node| lent.contains(&node.payload_addr()))
    {
        return;
    }
    let Some((Node::Paragraph(paragraph), rest)) =
        std::mem::take(&mut x.fallback).split_first_mut()
    else {
        return;
    };
    x.fallback = rest;
    let children = std::mem::take(&mut paragraph.children);
    if let Some(caption) = caption_mut(x) {
        caption.nodes = children;
    }
}

fn caption_mut<'r, 'a>(x: &'r mut BlockExtension<'a>) -> Option<&'r mut ExtensionSlot<'a>> {
    let slots = x.slots.as_deref_mut().unwrap_or_default();
    slots.iter_mut().find(|slot| slot.name == "caption")
}
