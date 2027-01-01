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

/// An expanded include without its content, and the definitions of its file by key.
struct File {
    include: Value,
    parent: Option<usize>,
    definitions: HashMap<String, Vec<Value>>,
}

/// The expanded includes of a document that holds copies.
#[derive(Default)]
pub(super) struct Includes {
    files: Vec<File>,
    /// The place in `files` by number.
    of: HashMap<usize, usize>,
}

/// What a node names: the files of its copies and the keys it looks up.
#[derive(Default)]
struct Named<'n> {
    files: BTreeSet<usize>,
    keys: BTreeSet<&'n str>,
}

impl Includes {
    pub(super) fn of(tree: &Tree) -> Self {
        let mut includes = Self::default();
        if holds_copies(tree.document()) {
            for node in &tree.document().children {
                includes.read(node, None, 1);
            }
        }
        includes
    }

    fn read(&mut self, node: &Node, parent: Option<usize>, depth: usize) {
        if depth > WALK_CAP {
            return;
        }
        let mut parent = parent;
        match node {
            Node::Include(include) if include.children.is_some() => {
                parent = self.open(include, parent).or(parent);
            }
            Node::LinkReferenceDefinition(x) => self.define(parent, &x.key, node),
            Node::AbbreviationDef(x) => self.define(parent, &x.key, node),
            _ => {}
        }
        node.for_each_child(&mut |child| self.read(child, parent, depth + 1));
        if let Some(slots) = extension_slots(node) {
            for child in slots.0.iter().flat_map(|slot| slot.nodes.iter()) {
                self.read(child, parent, depth + 1);
            }
        }
    }

    fn open(&mut self, include: &Include, parent: Option<usize>) -> Option<usize> {
        let shell = Node::Include(Box::new(Include {
            children: Some(Vec::new().into()),
            data: include.data.clone(),
            file: include.file.clone(),
            path: include.path.clone(),
            pos: include.pos.clone(),
            ..Default::default()
        }));
        let at = self.files.len();
        self.files.push(File {
            include: to_value(&shell).ok()?,
            parent,
            definitions: HashMap::new(),
        });
        if let Some(number) = copy_number(include.data.as_deref(), INCLUDE) {
            self.of.entry(number).or_insert(at);
        }
        Some(at)
    }

    fn define(&mut self, file: Option<usize>, key: &str, node: &Node) {
        if let Some(file) = file.and_then(|at| self.files.get_mut(at))
            && let Ok(definition) = to_value(node)
        {
            let all = file.definitions.entry(key.to_string()).or_default();
            all.push(definition);
        }
    }

    /// The includes whose files `node` names, each in those around it, with the definitions that `node` looks up.
    pub(super) fn named_in(&self, node: &Value) -> Vec<Value> {
        let mut named = Named::default();
        if !self.of.is_empty() {
            self.collect(node, &mut named);
        }
        let chain = |at: &usize| self.chain(*at, &named.keys);
        named.files.iter().filter_map(chain).collect()
    }

    fn chain(&self, at: usize, keys: &BTreeSet<&str>) -> Option<Value> {
        let mut inner = None;
        let mut next = Some(at);
        while let Some(file) = next.and_then(|at| self.files.get(at)) {
            let mut include = file.include.clone();
            let defined = keys.iter().filter_map(|key| file.definitions.get(*key));
            let children = defined.flatten().cloned().chain(inner);
            let children = children.collect::<Vec<_>>().into();
            include.as_object_mut()?.insert("children".into(), children);
            inner = Some(include);
            next = file.parent;
        }
        inner
    }

    fn collect<'n>(&self, value: &'n Value, named: &mut Named<'n>) {
        if let Some(items) = value.as_array() {
            items.iter().for_each(|item| self.collect(item, named));
        } else if let Some(fields) = value.as_object() {
            let files = [OWN, CONTENT].map(|field| copy_number(fields.get("data"), field));
            let files = files.iter().flatten();
            named
                .files
                .extend(files.filter_map(|number| self.of.get(number)));
            named
                .keys
                .extend(fields.get("key").and_then(|key| key.as_str()));
            fields.values().for_each(|field| self.collect(field, named));
        }
    }
}
