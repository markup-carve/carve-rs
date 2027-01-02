//! The files of copied titles in the fragments of a diff. A fragment holds one node, so it has neither the node that
//! names the file nor the include that the number means.

use super::compare::{ChangedDefinitions, results_differ};
use super::{Tree, Value};
use crate::ast::owned::{Document, Include, Node, to_value};
use crate::ast::preorder::{View, Walk, WalkMut};
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, OWN, RESTORED, copy_number, name_file};
use std::collections::{BTreeSet, HashMap};

fn holds_copies(doc: &Document) -> bool {
    let mut names = doc.extensions.iter().flatten();
    names.any(|extension| extension.name == COPY_FILE)
}

/// Names the file on each copied node that looks a key up.
pub(super) fn name_files(mut tree: Tree) -> Tree {
    if holds_copies(tree.document()) {
        tree.document.with_mut(|document| {
            name_inside(&mut document.children);
        });
        tree.json = std::sync::OnceLock::new();
    }
    tree
}

/// Takes out the includes that only resolve copies, which a profile would write as text. `doc` is the value of `tree`.
pub(super) fn drop_restored(doc: &mut Value, tree: &Tree) {
    if !holds_copies(tree.document()) {
        return;
    }
    let mut open = vec![doc];
    while let Some(value) = open.pop() {
        if !value.is_array() {
            let fields = value.as_object_mut().into_iter();
            open.extend(fields.flat_map(|fields| fields.values_mut()));
        } else if let Some(list) = value.as_array_mut() {
            list.retain(|node| {
                super::kind(node) != "include" || copy_number(node.get("data"), RESTORED).is_none()
            });
            open.extend(list);
        }
    }
}

fn name_inside(nodes: &mut [Node]) {
    let mut walk = WalkMut::new(nodes, None);
    while let Some((node, file)) = walk.next() {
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
        // An include brings its own file along.
        let whole = matches!(node, Node::Include(include) if include.children.is_some());
        let inside = content.or(file).filter(|_| !whole);
        walk.enter(node, View::All, &inside);
    }
}

/// An expanded include without its content, and the definitions of its file by key.
struct File {
    include: Value,
    parent: Option<usize>,
    definitions: HashMap<String, Vec<Value>>,
}

impl File {
    fn defined(&self, keys: &BTreeSet<&str>) -> Vec<Value> {
        let found: Vec<_> = if keys.len() < self.definitions.len() {
            let own = keys.iter().filter_map(|key| self.definitions.get(*key));
            own.flatten().collect()
        } else {
            let own = self.definitions.iter();
            let own = own.filter(|(key, _)| keys.contains(key.as_str()));
            own.flat_map(|(_, all)| all).collect()
        };
        found.into_iter().cloned().collect()
    }
}

/// The expanded includes of a document.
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
        let mut walk = Walk::new(&tree.document().children, None);
        while let Some((node, parent)) = walk.next() {
            let inside = includes.read(node, parent);
            walk.enter(node, View::All, &inside);
        }
        includes
    }

    /// The definitions that differ between the files of two sides. Where the files themselves differ, a number can mean
    /// another one and a key can be looked up in others, so all count.
    pub(super) fn changed(&self, next: &Self) -> ChangedDefinitions {
        let parents = |side: &Self| {
            side.files
                .iter()
                .map(|file| file.parent)
                .collect::<Vec<_>>()
        };
        let same_files = self.of == next.of && parents(self) == parents(next);
        let (old, new) = (self.defined(), next.defined());
        let differs = |name: &&(&str, &str)| {
            let pair = old.get(*name).zip(new.get(*name));
            !same_files
                || !pair.is_some_and(|(a, b)| {
                    let mut pairs = a.iter().zip(b);
                    a.len() == b.len()
                        && pairs.all(|((i, x), (j, y))| i == j && !results_differ(*x, *y))
                })
        };
        ChangedDefinitions::of(old.keys().chain(new.keys()).filter(differs).copied())
    }

    /// Each definition with the place of its file, by type and key.
    fn defined(&self) -> HashMap<(&str, &str), Vec<(usize, &Value)>> {
        let mut found: HashMap<_, Vec<_>> = HashMap::new();
        for (at, file) in self.files.iter().enumerate() {
            for (key, all) in &file.definitions {
                for definition in all {
                    let name = (super::kind(definition), key.as_str());
                    found.entry(name).or_default().push((at, definition));
                }
            }
        }
        found
    }

    /// Reads an include. Returns the file of what `node` holds.
    fn read(&mut self, node: &Node, parent: Option<usize>) -> Option<usize> {
        let Node::Include(include) = node else {
            return parent;
        };
        let Some(children) = &include.children else {
            return parent;
        };
        let file = self.open(include, parent).or(parent);
        for child in children {
            match child {
                Node::LinkReferenceDefinition(x) => self.define(file, &x.key, child),
                Node::AbbreviationDef(x) => self.define(file, &x.key, child),
                Node::Footnote(x) => self.define(file, &x.key, child),
                _ => {}
            }
        }
        file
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

    /// The first definition of a key wins (C2-N-054).
    fn define(&mut self, file: Option<usize>, key: &str, node: &Node) {
        let Some(file) = file.and_then(|at| self.files.get_mut(at)) else {
            return;
        };
        let all = file.definitions.entry(key.to_string()).or_default();
        let name = node.type_name();
        if all.iter().all(|known| super::kind(known) != name)
            && let Ok(definition) = to_value(node)
        {
            all.push(definition);
        }
    }

    /// The includes whose files `node` names, in those around them, with the definitions that `node` looks up.
    pub(super) fn named_in(&self, node: &Value) -> Vec<Value> {
        let mut named = Named::default();
        if !self.of.is_empty() {
            self.collect(node, &mut named);
        }
        for at in named.files.clone() {
            let mut next = self.files.get(at).and_then(|file| file.parent);
            while let Some(at) = next.filter(|at| named.files.insert(*at)) {
                next = self.files.get(at).and_then(|file| file.parent);
            }
        }
        // A file stands behind the one that includes it.
        let mut inside: HashMap<Option<usize>, Vec<Value>> = HashMap::new();
        for at in named.files.iter().rev() {
            let Some(file) = self.files.get(*at) else {
                continue;
            };
            let mut children = file.defined(&named.keys);
            children.extend(inside.remove(&Some(*at)).unwrap_or_default());
            let mut include = file.include.clone();
            if let Some(fields) = include.as_object_mut() {
                fields.insert("children".into(), children.into());
            }
            inside.entry(file.parent).or_default().push(include);
        }
        inside.remove(&None).unwrap_or_default()
    }

    fn collect<'n>(&self, value: &'n Value, named: &mut Named<'n>) {
        let mut open = vec![value];
        while let Some(value) = open.pop() {
            open.extend(value.as_array().into_iter().flatten());
            let Some(fields) = value.as_object() else {
                continue;
            };
            let files = [OWN, CONTENT].map(|field| copy_number(fields.get("data"), field));
            let files = files.iter().flatten();
            named
                .files
                .extend(files.filter_map(|number| self.of.get(number)));
            named
                .keys
                .extend(fields.get("key").and_then(|key| key.as_str()));
            open.extend(fields.values());
        }
    }
}
