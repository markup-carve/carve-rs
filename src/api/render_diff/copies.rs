//! The files of copied titles in the fragments of a diff. A fragment holds one node, so it has neither the node that
//! names the file nor the include that the number means.

use super::identity::{extension_slots, extension_slots_mut};
use super::{Tree, Value};
use crate::ast::owned::{Document, Include, Node, to_value};
use crate::resolve::WALK_CAP;
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, OWN, copy_number, name_file};
use std::collections::{BTreeSet, HashMap};

fn holds_copies(doc: &Document) -> bool {
    let mut names = doc.extensions.iter().flatten();
    names.any(|extension| extension.name == COPY_FILE)
}

/// Names the file on each copied node that looks a key up.
pub(super) fn name_files(mut tree: Tree) -> Tree {
    if holds_copies(tree.document()) {
        tree.document.with_mut(|document| {
            for node in &mut document.children {
                name_inside(node, None, 1);
            }
        });
        tree.json = std::sync::OnceLock::new();
    }
    tree
}

fn name_inside(node: &mut Node, file: Option<usize>, depth: usize) {
    if depth > WALK_CAP {
        return;
    }
    let own = copy_number(node.data(), OWN);
    let content = copy_number(node.data(), CONTENT);
    let file = own.or(file);
    if let (None, Some(file)) = (own, file) {
        match node {
            Node::Link(x) => name_file(&mut x.data, OWN, file),
            Node::Image(x) => name_file(&mut x.data, OWN, file),
            Node::Abbreviation(x) => name_file(&mut x.data, OWN, file),
            Node::FootnoteRef(x) => name_file(&mut x.data, OWN, file),
            _ => {}
        }
    }
    let inside = content.or(file);
    node.for_each_child_mut(&mut |child| name_inside(child, inside, depth + 1));
    if let Some(slots) = extension_slots_mut(node) {
        for child in slots.0.iter_mut().flat_map(|slot| slot.nodes.iter_mut()) {
            name_inside(child, inside, depth + 1);
        }
    }
}

/// The numbered includes of a document with only the definitions in them.
#[derive(Default)]
pub(super) struct Includes {
    /// Each outermost include with those inside it.
    outer: Vec<Value>,
    /// The place in `outer` by number.
    of: HashMap<usize, usize>,
}

impl Includes {
    pub(super) fn of(tree: &Tree) -> Self {
        let mut includes = Self::default();
        if !holds_copies(tree.document()) {
            return includes;
        }
        let mut found = Vec::new();
        for node in &tree.document().children {
            definitions_of(node, &mut found, 1);
        }
        for include in &found {
            if let Ok(json) = to_value(include) {
                includes.register(include);
                includes.outer.push(json);
            }
        }
        includes
    }

    fn register(&mut self, include: &Node) {
        if let Some(number) = copy_number(include.data(), INCLUDE) {
            self.of.entry(number).or_insert(self.outer.len());
        }
        include.for_each_child(&mut |child| self.register(child));
    }

    /// The includes whose files `node` names.
    pub(super) fn named_in(&self, node: &Value) -> impl Iterator<Item = &Value> {
        let mut places = BTreeSet::new();
        if !self.of.is_empty() {
            self.collect(node, &mut places);
        }
        places.into_iter().filter_map(|at| self.outer.get(at))
    }

    fn collect(&self, value: &Value, places: &mut BTreeSet<usize>) {
        if let Some(items) = value.as_array() {
            items.iter().for_each(|item| self.collect(item, places));
        } else if let Some(fields) = value.as_object() {
            let named = [OWN, CONTENT].map(|field| copy_number(fields.get("data"), field));
            places.extend(
                named
                    .iter()
                    .flatten()
                    .filter_map(|number| self.of.get(number)),
            );
            fields
                .values()
                .for_each(|field| self.collect(field, places));
        }
    }
}

/// The outermost expanded includes at and below `node`, each with the definitions and the includes of its file.
fn definitions_of(node: &Node, found: &mut Vec<Node>, depth: usize) {
    if depth > WALK_CAP {
        return;
    }
    if let Node::Include(include) = node
        && let Some(children) = &include.children
    {
        let mut kept = Vec::new();
        for child in children {
            match child {
                Node::LinkReferenceDefinition(_) | Node::AbbreviationDef(_) => {
                    kept.push(child.clone());
                }
                _ => definitions_of(child, &mut kept, depth + 1),
            }
        }
        found.push(Node::Include(Box::new(Include {
            children: Some(kept.into()),
            data: include.data.clone(),
            file: include.file.clone(),
            path: include.path.clone(),
            pos: include.pos.clone(),
            ..Default::default()
        })));
        return;
    }
    node.for_each_child(&mut |child| definitions_of(child, found, depth + 1));
    if let Some(slots) = extension_slots(node) {
        for child in slots.0.iter().flat_map(|slot| slot.nodes.iter()) {
            definitions_of(child, found, depth + 1);
        }
    }
}
