//! What the file names in the nodes of a view mean, to give a view that a document transform returns what it lost of them
//! (C2-N-092). A transform can remove an include, its number or the name in a node.

use super::lost::{Key, Lost, Spot};
use super::moved::Definitions;
use crate::api::extension::ExtensionDeclaration;
use crate::ast::owned::{Document, Include, Node, node_to_value};
use crate::ast::preorder::{View, Walk, any, visit, visit_mut};
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, OWN, RESTORED, copy_number, name_file};
use serde_json::Value;
use std::collections::hash_map::{Entry, HashMap};
use std::collections::{BTreeSet, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::mem::discriminant;

/// An included file that a node names, or that holds the include of one.
#[derive(Debug, Clone)]
struct NamedFile {
    /// The number of the file around it, 0 for the document.
    parent: usize,
    /// The include, with only the definitions of its file.
    include: Include,
}

impl NamedFile {
    fn of(include: &Include, parent: usize) -> Self {
        let children = include.children.iter().flatten();
        let definitions = children.filter(|n| {
            matches!(
                n,
                Node::LinkReferenceDefinition(_) | Node::AbbreviationDef(_) | Node::Footnote(_)
            )
        });
        let include = Include {
            children: Some(definitions.cloned().collect()),
            data: include.data.clone(),
            file: include.file.clone(),
            options: include.options.clone(),
            path: include.path.clone(),
            pos: include.pos.clone(),
            ..Include::default()
        };
        Self { parent, include }
    }
}

/// What tells an expanded include from others, the closest first: its file, path, options and position with those of the
/// includes around it, its own, those of all without the positions, its own without the position.
type Identity = [u64; 4];

/// An include with a number.
#[derive(Debug)]
struct Numbered {
    number: usize,
    identity: Identity,
    /// The transform does not get it.
    restored: bool,
}

/// The names in a view that a document transform is to read, and the files that they mean.
#[derive(Debug)]
pub(crate) struct Named<'v> {
    /// What the transform gets.
    given: &'v Document,
    declaration: ExtensionDeclaration,
    files: HashMap<usize, NamedFile>,
    /// Every include with a number, an outer one before those in it.
    includes: Vec<Numbered>,
    /// The nodes of each key that some node with a name has, in the order of the walk.
    spots: HashMap<Key, Vec<Spot>>,
    defined: Definitions,
    state: RandomState,
}

/// `view` without the includes that only resolve copies, for a transform that could put their definitions into the document.
/// `None` where it has none.
pub(crate) fn without_restored(view: &Document) -> Option<Document> {
    let declared = view.extensions.iter().flatten().any(|own| own.name == COPY_FILE);
    if !declared || !any(&view.children, View::All, is_restored) {
        return None;
    }
    let mut view = view.clone();
    view.children.retain(|n| !is_restored(n));
    visit_mut(&mut view.children, View::All, |n| {
        if let Node::Include(include) = n
            && let Some(children) = &mut include.children
        {
            children.retain(|n| !is_restored(n));
        }
        true
    });
    Some(view)
}

fn is_restored(n: &Node) -> bool {
    matches!(n, Node::Include(_)) && copy_number(n.data(), RESTORED).is_some()
}

impl<'v> Named<'v> {
    /// `given` is the `view` [`without_restored`]. `None` for a view without names.
    pub(crate) fn of(view: &Document, given: &'v Document) -> Option<Self> {
        let mut declared = view.extensions.iter().flatten();
        let declaration = declared.find(|extension| extension.name == COPY_FILE)?.clone();
        let mut named = Self {
            given,
            declaration,
            files: HashMap::new(),
            includes: Vec::new(),
            spots: HashMap::new(),
            defined: Definitions::default(),
            state: RandomState::new(),
        };
        let (mut keys, mut files) = (HashSet::new(), BTreeSet::new());
        visit(&view.children, View::All, |n| {
            let names = [OWN, CONTENT].map(|field| copy_number(n.data(), field));
            files.extend(names.into_iter().flatten());
            if let Some(key) = Key::of(n).filter(|key| copy_number(n.data(), key.field()).is_some()) {
                keys.insert(key);
            }
            true
        });
        if files.is_empty() {
            return None;
        }
        named.spots = named.spots_of(given, |key| keys.contains(key));
        named.keep(view, files);
        named.defined = Definitions::of(view, |n| named.content(n));
        Some(named)
    }

    /// The nodes of each key that `wanted` takes.
    fn spots_of(&self, view: &Document, wanted: impl Fn(&Key) -> bool) -> HashMap<Key, Vec<Spot>> {
        let mut spots: HashMap<Key, Vec<Spot>> = HashMap::new();
        let mut keyed = 0;
        visit(&view.children, View::All, |n| {
            let Some(key) = Key::of(n) else {
                return true;
            };
            let number = keyed;
            keyed += 1;
            if wanted(&key) {
                let name = copy_number(n.data(), key.field());
                let (content, placed) = (self.content(n), n.pos().is_some());
                spots.entry(key).or_default().push(Spot { name, number, content, placed });
            }
            true
        });
        spots
    }

    /// The hash of `n` without `data` and positions.
    fn content(&self, n: &Node) -> u64 {
        let mut json = node_to_value(n).unwrap_or_default();
        let mut open = vec![&mut json];
        while let Some(value) = open.pop() {
            if let Value::Object(fields) = value {
                fields.remove("data");
                fields.remove("pos");
                open.extend(fields.values_mut());
            } else {
                open.extend(value.as_array_mut().into_iter().flatten());
            }
        }
        self.state.hash_one(json.to_string())
    }

    /// Keeps the includes, and of the files with the numbers `named` and those around them what they define.
    fn keep(&mut self, view: &Document, named: BTreeSet<usize>) {
        let mut found = HashMap::new();
        for (include, identity, parent) in self.expanded(&view.children) {
            let data = include.data.as_deref();
            if let Some(number) = copy_number(data, INCLUDE)
                && let Entry::Vacant(entry) = found.entry(number)
            {
                entry.insert((include, parent));
                let restored = copy_number(data, RESTORED).is_some();
                self.includes.push(Numbered { number, identity, restored });
            }
        }
        let mut open: Vec<_> = named.into_iter().collect();
        while let Some(number) = open.pop() {
            if let Some((include, parent)) = found.remove(&number) {
                self.files.insert(number, NamedFile::of(include, parent));
                open.push(parent);
            }
        }
    }

    /// The expanded includes in the order of the walk, each with the number of the file around it.
    fn expanded<'n>(&self, nodes: &'n [Node]) -> Vec<(&'n Include, Identity, usize)> {
        let mut found = Vec::new();
        let mut walk = Walk::new(nodes, ([0; 2], 0));
        while let Some((n, (mut around, mut outer))) = walk.next() {
            if let Node::Include(include) = n
                && include.children.is_some()
            {
                let options = include.options.as_ref().map(serde_json::to_string);
                let own = self.state.hash_one((&*include.path, include.file.as_deref(), options.and_then(Result::ok)));
                let pos = include.pos.as_ref().map(|pos| (pos.start_offset, pos.end_offset));
                let placed = self.state.hash_one((own, pos));
                let [chain, bare] = around;
                around = [(placed, chain), (own, bare)].map(|own| self.state.hash_one(own));
                let [chain, bare] = around;
                found.push((&**include, [chain, placed, bare, own], outer));
                outer = copy_number(include.data.as_deref(), INCLUDE).unwrap_or(outer);
            }
            walk.enter(n, View::All, &(around, outer));
        }
        found
    }

    /// Gives the names back that a transform took from `view`. False where none is gone.
    pub(crate) fn mend(&self, view: &mut Document) -> bool {
        let names = self.lost_names(view);
        let (numbers, missing) = self.lost_includes(view);
        let missing: Vec<_> = missing.into_iter().filter(|number| self.files.contains_key(number)).collect();
        let declared = view.extensions.iter().flatten().any(|own| own.name == COPY_FILE);
        let complete = missing.is_empty() && numbers.iter().all(Option::is_none);
        if complete && names.is_empty() && declared {
            return false;
        }
        if !declared {
            let list = view.extensions.get_or_insert_default();
            list.push(self.declaration.clone());
            list.sort_by(|a, b| a.name.cmp(&b.name));
        }
        let mut mend = Mend {
            names,
            keyed: 0,
            numbers: numbers.into_iter(),
        };
        visit_mut(&mut view.children, View::All, |n| {
            mend.node(n);
            true
        });
        if !missing.is_empty() {
            self.add_files(view, &missing);
        }
        true
    }

    /// For each expanded include of `view` the one that it was, where it has no number now, and the numbers that no
    /// include has, those of an outer file first.
    fn lost_includes(&self, view: &Document) -> (Vec<Option<&Numbered>>, Vec<usize>) {
        let found = self.expanded(&view.children);
        let number = |include: &Include| copy_number(include.data.as_deref(), INCLUDE);
        let held: HashSet<_> = found.iter().filter_map(|(include, ..)| number(include)).collect();
        let mut left: Vec<_> = self.includes.iter().filter(|own| !own.restored && !held.contains(&own.number)).collect();
        let mut given = vec![None; found.len()];
        let mut found_again = HashSet::new();
        let mut open: Vec<_> = found.iter().enumerate().filter(|(_, (include, ..))| number(include).is_none()).collect();
        for level in 0..4 {
            if left.is_empty() || open.is_empty() {
                break;
            }
            let at = |identity: &Identity| identity.get(level).copied();
            let mut old: HashMap<_, Vec<&Numbered>> = HashMap::new();
            for own in &left {
                old.entry(at(&own.identity)).or_default().push(own);
            }
            let mut met: HashMap<_, usize> = HashMap::new();
            let mut taken = HashSet::new();
            open.retain(|(place, (_, identity, _))| {
                let Some(equal) = old.get(&at(identity)) else {
                    return true;
                };
                // A claimed body holds an include in the slot and in the fallback, so the numbers start again.
                let index = met.entry(at(identity)).or_default();
                let own = equal.get(*index % equal.len()).copied();
                *index += 1;
                taken.extend(own.map(|own| own.number));
                if let Some(slot) = given.get_mut(*place) {
                    *slot = own;
                }
                false
            });
            left.retain(|own| !taken.contains(&own.number));
            found_again.extend(taken);
        }
        let numbers = self.includes.iter().map(|own| own.number);
        (given, numbers.filter(|number| !held.contains(number) && !found_again.contains(number)).collect())
    }

    /// The names to write, by the number of the node.
    fn lost_names(&self, view: &Document) -> HashMap<usize, usize> {
        let mut lost = Lost::default();
        for (key, after) in self.spots_of(view, |key| self.spots.contains_key(key)) {
            if let Some(before) = self.spots.get(&key) {
                lost.find_equal(&key, before, &after);
            }
        }
        for (key, before) in &self.spots {
            lost.gone(key, before);
        }
        if !lost.left.is_empty() {
            self.add_rekeyed(&mut lost, view);
            lost.find_in_place(&self.state, self.given, view);
        }
        lost.names
    }

    /// Adds the nodes of `view` whose key no node with a name had, other than those that were there before.
    fn add_rekeyed(&self, lost: &mut Lost, view: &Document) {
        let now = self.spots_of(view, |key| !self.spots.contains_key(key));
        if now.is_empty() {
            return;
        }
        let before = self.spots_of(self.given, |key| now.contains_key(key));
        for (key, spots) in &now {
            let old: HashSet<_> = before.get(key).into_iter().flatten().map(|own| own.content).collect();
            let kind = discriminant(key);
            for own in spots {
                if own.name.is_some() {
                    lost.kept.push((kind, *own));
                } else if !old.contains(&own.content) {
                    lost.open.push((kind, *own));
                }
            }
        }
    }

    /// Adds each of the `missing` files where its include stood, with only its definitions. It is not written.
    fn add_files(&self, view: &mut Document, missing: &[usize]) {
        let moved = self.defined.moved(view, |n| self.content(n));
        let mut inside: HashMap<usize, Vec<Node>> = HashMap::new();
        // A file goes into the one around it, so that one comes later.
        for number in missing.iter().rev() {
            let Some(file) = self.files.get(number) else {
                continue;
            };
            let mut include = file.include.clone();
            name_file(&mut include.data, RESTORED, 1);
            let own = include.children.take().unwrap_or_default();
            let mut children = moved.restored(*number, &own, &self.around(file));
            children.extend(inside.remove(number).unwrap_or_default());
            include.children = Some(children.into());
            inside.entry(file.parent).or_default().push(Node::Include(Box::new(include)));
        }
        let top = inside.remove(&0);
        visit_mut(&mut view.children, View::All, |n| {
            add_inside(n, &inside);
            true
        });
        view.children.extend(top.into_iter().flatten());
    }

    /// The files around `file`, the closest first.
    fn around(&self, file: &NamedFile) -> Vec<usize> {
        let outer = |number: &usize| self.files.get(number).map(|own| own.parent);
        std::iter::successors(Some(file.parent), outer).collect()
    }
}

struct Mend<'n> {
    names: HashMap<usize, usize>,
    /// How many nodes with a key the walk has met.
    keyed: usize,
    /// What to write into each expanded include.
    numbers: std::vec::IntoIter<Option<&'n Numbered>>,
}

impl Mend<'_> {
    fn node(&mut self, n: &mut Node) {
        if let Node::Include(include) = n {
            if include.children.is_some()
                && let Some(own) = self.numbers.next().flatten()
            {
                name_file(&mut include.data, INCLUDE, own.number);
            }
        } else if let Some(key) = Key::of(n) {
            let name = self.names.get(&self.keyed).copied();
            self.keyed += 1;
            if let (Some(name), Some(data)) = (name, data_mut(n)) {
                name_file(data, key.field(), name);
            }
        }
    }
}

/// Puts the nodes of `inside` at the end of each include with their number.
fn add_inside(n: &mut Node, inside: &HashMap<usize, Vec<Node>>) {
    if let Node::Include(include) = n
        && let Some(number) = copy_number(include.data.as_deref(), INCLUDE)
        && let (Some(nodes), Some(children)) = (inside.get(&number), &mut include.children)
    {
        children.extend(nodes.iter().cloned());
    }
}

/// The `data` of a node that looks a key up or defines one.
pub(super) fn data_mut(n: &mut Node) -> Option<&mut Option<Box<Value>>> {
    match n {
        Node::Link(x) => Some(&mut x.data),
        Node::Image(x) => Some(&mut x.data),
        Node::Abbreviation(x) => Some(&mut x.data),
        Node::FootnoteRef(x) => Some(&mut x.data),
        Node::Footnote(x) => Some(&mut x.data),
        Node::LinkReferenceDefinition(x) => Some(&mut x.data),
        Node::AbbreviationDef(x) => Some(&mut x.data),
        _ => None,
    }
}
