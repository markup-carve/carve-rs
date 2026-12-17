//! Reconcile loaded destinations with the edited document before the writer checks them.

use std::collections::{HashMap, HashSet, VecDeque};

use super::PmNode;
use crate::api::Tree;
use crate::ast::{
    Node as View,
    owned::{Link, Node, Str},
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
    let marks = node
        .marks
        .iter_mut()
        .flatten()
        .filter_map(|mark| mark.attrs.as_mut());
    for attrs in marks.chain(node.attrs.iter_mut()) {
        if let Some(fields) = attrs.get_mut("carve")
            && fields.get("refForm").is_some()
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
    definitions: HashSet<Str>,
    strings: HashMap<(usize, usize), Str>,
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
                let href = l.href.map(|text| self.shared(text));
                let tooltip = l.tooltip.map(|text| self.shared(text));
                self.links.push_back((href, tooltip));
            }
            _ => {}
        }
        node.for_each_child(&mut |child| self.collect(child));
    }

    // The resolved view lives for this entire pass. Repeated references
    // borrow the same definition fields, even when those fields are long.
    fn shared(&mut self, text: &str) -> Str {
        self.strings
            .entry((text.as_ptr().addr(), text.len()))
            .or_insert_with(|| text.into())
            .clone()
    }

    fn link(&mut self, link: &mut Link) {
        let Some((href, tooltip)) = self.links.pop_front() else {
            return;
        };
        let (Some(key), Some(old)) = (&link.key, &link.href) else {
            return;
        };
        let follows = if self.definitions.contains(key) {
            href.as_ref() == Some(old)
        } else {
            old.starts_with('#') && !self.removed.contains(key.as_str())
        };
        if follows && href.is_some() {
            link.href = href;
            link.tooltip = tooltip;
            return;
        }
        link.href = Some(
            old.replace(' ', "%20")
                .replace('\t', "%09")
                .replace('\n', "%0A")
                .into(),
        );
        link.key = None;
        link.namespace = None;
        link.ref_form = None;
    }

    fn apply(&mut self, node: &mut Node) {
        match node {
            Node::Heading(h) => h.generated_id = self.headings.pop_front().flatten(),
            Node::Link(l) if l.key.is_some() => self.link(l),
            _ => {}
        }
        node.for_each_child_mut(&mut |child| self.apply(child));
    }
}

pub(super) fn refresh(tree: &mut Tree, defined: HashSet<String>) {
    if !tree.document().children.iter().any(has_reference) {
        return;
    }
    let mut targets = Targets {
        removed: defined,
        ..Targets::default()
    };
    for node in &tree.document().children {
        if let Node::LinkReferenceDefinition(d) = node {
            targets.definitions.insert(d.key.clone());
        }
    }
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
