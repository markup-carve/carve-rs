//! Reconcile loaded destinations with the edited document before the writer checks them.

use std::collections::{HashSet, VecDeque};

use super::PmNode;
use crate::api::Tree;
use crate::ast::{
    Node as View,
    owned::{Node, Str},
};

pub(super) fn fragment_definitions(tree: &Tree) -> HashSet<&str> {
    tree.document()
        .children
        .iter()
        .filter_map(|node| match node {
            Node::LinkReferenceDefinition(d) if d.href.starts_with('#') => Some(d.key.as_ref()),
            _ => None,
        })
        .collect()
}

/// Only a fragment address needs a marker: any other address already
/// distinguishes a definition from a heading with the same name.
pub(super) fn mark_definitions(node: &mut PmNode, keys: &HashSet<&str>) {
    if keys.is_empty() {
        return;
    }
    for mark in node.marks.iter_mut().flatten() {
        if let Some(fields) = mark.attrs.as_mut().and_then(|a| a.get_mut("carve"))
            && fields
                .get("key")
                .and_then(|v| v.as_str())
                .is_some_and(|k| keys.contains(k))
        {
            fields["$defined"] = true.into();
        }
    }
    for child in node.content.iter_mut().flatten() {
        mark_definitions(child, keys);
    }
}

fn has_reference(node: &Node) -> bool {
    if let Node::Link(link) = node {
        return link.key.is_some() && link.href.is_some();
    }
    let mut found = false;
    node.for_each_child(&mut |child| found = found || has_reference(child));
    found
}

#[derive(Default)]
struct Targets {
    headings: VecDeque<Option<Str>>,
    links: VecDeque<(Option<Str>, Option<Str>)>,
    removed: HashSet<String>,
}

impl Targets {
    // Resolution keeps the unflattened tree's slot order. Copy only reference
    // results back, leaving unrelated editor fields and source positions alone.
    fn collect(&mut self, node: &View<'_>) {
        match node {
            View::Heading(h) => self.headings.push_back(h.generated_id.map(Into::into)),
            View::Link(l) if l.key.is_some() => {
                self.links
                    .push_back((l.href.map(Into::into), l.tooltip.map(Into::into)));
            }
            _ => {}
        }
        node.for_each_child(&mut |child| self.collect(child));
    }

    fn apply(&mut self, node: &mut Node) {
        match node {
            Node::Heading(h) => h.generated_id = self.headings.pop_front().flatten(),
            Node::Link(l) if l.key.is_some() => {
                if let Some((href, tooltip)) = self.links.pop_front()
                    && let Some(old) = &l.href
                {
                    if href.is_some()
                        && !l
                            .key
                            .as_deref()
                            .is_some_and(|key| self.removed.contains(key))
                    {
                        l.href = href;
                        l.tooltip = tooltip;
                    } else {
                        l.href = Some(
                            old.replace(' ', "%20")
                                .replace('\t', "%09")
                                .replace('\n', "%0A")
                                .into(),
                        );
                        l.key = None;
                        l.namespace = None;
                        l.ref_form = None;
                    }
                }
            }
            _ => {}
        }
        node.for_each_child_mut(&mut |child| self.apply(child));
    }
}

pub(super) fn refresh(tree: &mut Tree, mut defined: HashSet<String>) {
    if !tree.document().children.iter().any(has_reference) {
        return;
    }
    for node in &tree.document().children {
        if let Node::LinkReferenceDefinition(d) = node {
            defined.remove(d.key.as_str());
        }
    }
    let mut targets = Targets {
        removed: defined,
        ..Targets::default()
    };
    let arena = crate::Arena::new();
    let mut view = tree.document().in_arena(&arena);
    let _ = crate::resolve_tree_unflattened(&mut view, &crate::RenderOptions::default(), &arena);
    for child in view.children.iter() {
        targets.collect(child);
    }
    tree.document.with_mut(|doc| {
        for child in &mut doc.children {
            targets.apply(child);
        }
    });
}
