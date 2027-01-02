//! What the file names in the nodes of a view mean, to give a view that a document transform returns what it lost of them
//! (C2-N-092). A transform can remove an include, its number or the name in a node.

use crate::api::extension::ExtensionDeclaration;
use crate::ast::owned::{Document, Include, Node, node_to_value};
use crate::ast::preorder::{View, Walk, visit, visit_mut};
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, OWN, RESTORED, copy_number, name_file};
use serde_json::Value;
use std::collections::hash_map::{Entry, HashMap};
use std::collections::{BTreeSet, HashSet};
use std::hash::{BuildHasher, RandomState};

/// What a node with a name looks up.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Link(String),
    Image(String),
    Abbreviation(String),
    Note(String),
    /// The target of the link around a copied title.
    Title(String),
}

impl Key {
    fn of(n: &Node) -> Option<Self> {
        Some(match n {
            Node::Link(x) => match &x.key {
                Some(key) => Self::Link(key.to_string()),
                None => Self::Title(x.href.as_deref().filter(|href| href.starts_with('#'))?.to_string()),
            },
            Node::Image(x) => Self::Image(x.key.as_deref()?.to_string()),
            Node::Abbreviation(x) => Self::Abbreviation(x.key.to_string()),
            Node::FootnoteRef(x) => Self::Note(x.key.to_string()),
            _ => return None,
        })
    }

    /// The field that holds the name.
    const fn field(&self) -> &'static str {
        if matches!(self, Self::Title(_)) { CONTENT } else { OWN }
    }
}

/// A node with a [`Key`].
#[derive(Debug, Clone, Copy)]
struct Spot {
    name: Option<usize>,
    /// The hash of what the node holds without `data` and positions.
    content: u64,
    /// Whether it has a position, as what an author wrote does and a copy does not.
    placed: bool,
}

/// What equal nodes share.
type Print = (u64, bool);

impl Spot {
    const fn print(&self) -> Print {
        (self.content, self.placed)
    }
}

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
    restored: bool,
}

/// The names in a view that a document transform is to read, and the files that they mean.
#[derive(Debug)]
pub(crate) struct Named {
    declaration: ExtensionDeclaration,
    files: HashMap<usize, NamedFile>,
    /// Every include with a number, an outer one before those in it.
    includes: Vec<Numbered>,
    /// The nodes of each key that some node with a name has, in the order of the walk.
    spots: HashMap<Key, Vec<Spot>>,
    /// Where the definition of each key in each file stands.
    defined: HashMap<(usize, DefinitionKey), Option<Span>>,
    state: RandomState,
}

impl Named {
    /// `None` for a view without names.
    pub(crate) fn of(view: &Document) -> Option<Self> {
        let mut declared = view.extensions.iter().flatten();
        let declaration = declared.find(|extension| extension.name == COPY_FILE)?.clone();
        let mut named = Self {
            declaration,
            files: HashMap::new(),
            includes: Vec::new(),
            spots: HashMap::new(),
            defined: HashMap::new(),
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
        named.spots = named.spots_of(view, |key| keys.contains(key));
        named.keep(view, files);
        let defined = definitions(view).into_iter();
        named.defined = defined.map(|(key, n)| (key, span(n))).collect();
        Some(named)
    }

    /// The nodes of each key that `wanted` takes.
    fn spots_of(&self, view: &Document, wanted: impl Fn(&Key) -> bool) -> HashMap<Key, Vec<Spot>> {
        let mut spots: HashMap<Key, Vec<Spot>> = HashMap::new();
        visit(&view.children, View::All, |n| {
            if let Some(key) = Key::of(n).filter(|key| wanted(key)) {
                let name = copy_number(n.data(), key.field());
                let (content, placed) = (self.content(n), n.pos().is_some());
                spots.entry(key).or_default().push(Spot { name, content, placed });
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
            places: HashMap::new(),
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
        let mut left: Vec<_> = self.includes.iter().filter(|own| !held.contains(&own.number)).collect();
        let mut given = vec![None; found.len()];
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
        }
        (given, left.into_iter().map(|own| own.number).collect())
    }

    /// The names to write, for each key that lost one: `None` for a node that stays as it is.
    fn lost_names(&self, view: &Document) -> HashMap<Key, Vec<Option<usize>>> {
        let left = self.spots_of(view, |key| self.spots.contains_key(key));
        let names = left.into_iter().filter_map(|(key, left)| {
            let names = restored(self.spots.get(&key)?, &left);
            names.iter().any(Option::is_some).then_some((key, names))
        });
        names.collect()
    }

    /// Adds each of the `missing` files where its include stood, with only its definitions. It is not written.
    fn add_files(&self, view: &mut Document, missing: &[usize]) {
        let defined = definitions(view);
        let mut inside: HashMap<usize, Vec<Node>> = HashMap::new();
        // A file goes into the one around it, so that one comes later.
        for number in missing.iter().rev() {
            let Some(file) = self.files.get(number) else {
                continue;
            };
            let mut include = file.include.clone();
            name_file(&mut include.data, RESTORED, 1);
            let mut children: Vec<_> = include.children.take().into_iter().flatten().collect();
            children.retain(|n| !self.moved_out(n, file, &defined));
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

    /// Whether a lookup from the file around `file` finds the definition, as where a transform put the blocks of an include
    /// in its place. The transform may have edited it there.
    fn moved_out(&self, definition: &Node, file: &NamedFile, defined: &Definitions) -> bool {
        let Some(key) = definition_key(definition) else {
            return false;
        };
        let mut parent = Some(file.parent);
        while let Some(number) = parent {
            let place = (number, key.clone());
            if let Some(first) = defined.get(&place) {
                let at = span(first);
                return match self.defined.get(&place) {
                    None => at.is_none() || at == span(definition),
                    Some(own) => at.is_some() && at == span(definition) && at != *own,
                } || self.content(first) == self.content(definition);
            }
            parent = self.files.get(&number).map(|file| file.parent);
        }
        false
    }
}

/// The type and the key of a definition.
type DefinitionKey = (&'static str, String);

/// The first definition of each key that stands directly in a file, by the number of the file.
type Definitions<'n> = HashMap<(usize, DefinitionKey), &'n Node>;

/// Start and end of a node in its file.
type Span = (u32, u32);

fn definition_key(n: &Node) -> Option<DefinitionKey> {
    let key = match n {
        Node::Footnote(x) => &x.key,
        Node::LinkReferenceDefinition(x) => &x.key,
        Node::AbbreviationDef(x) => &x.key,
        _ => return None,
    };
    Some((n.type_name(), key.to_string()))
}

fn span(n: &Node) -> Option<Span> {
    n.pos().map(|pos| (pos.start_offset, pos.end_offset))
}

fn definitions(view: &Document) -> Definitions<'_> {
    let mut defined = Definitions::new();
    let mut walk = Walk::new(&view.children, Some(0));
    while let Some((n, file)) = walk.next() {
        if let (Some(file), Some(key)) = (file, definition_key(n)) {
            defined.entry((file, key)).or_insert(n);
        }
        // Only what stands directly in a file is in the scope of it.
        let inside = match n {
            Node::Include(include) => copy_number(include.data.as_deref(), INCLUDE),
            _ => None,
        };
        walk.enter(n, View::All, &inside);
    }
    defined
}

/// The names for the nodes `after` a transform that have none, by those `before` it. Each is that of an equal node where
/// one is left over, else of any node of the key.
fn restored(before: &[Spot], after: &[Spot]) -> Vec<Option<usize>> {
    let mut names = vec![None; after.len()];
    if after.iter().all(|own| own.name.is_some()) {
        return names;
    }
    // Where the transform removed the positions, only the content tells.
    let positions = after.iter().any(|own| own.placed);
    let mut pairs = before.iter().zip(after);
    let in_place = pairs.all(|(old, own)| {
        old.content == own.content
            && (!positions || old.placed == own.placed)
            && (own.name.is_none() || own.name == old.name)
    });
    if before.len() == after.len() && in_place {
        for (name, (old, own)) in names.iter_mut().zip(before.iter().zip(after)) {
            *name = old.name.filter(|_| own.name.is_none());
        }
        return names;
    }
    let mut left = without_kept(before, after);
    let mut open: Vec<usize> = (0..after.len())
        .filter(|at| after.get(*at).is_some_and(|own| own.name.is_none()))
        .collect();
    let groups: [fn(&Spot) -> Option<Print>; 2] = [|own| Some(own.print()), |_| None];
    for group in groups {
        let mut old: HashMap<Option<Print>, Vec<Option<usize>>> = HashMap::new();
        for own in &left {
            old.entry(group(own)).or_default().push(own.name);
        }
        let mut places: HashMap<Option<Print>, Vec<usize>> = HashMap::new();
        for at in &open {
            let own = after.get(*at).and_then(group);
            places.entry(own).or_default().push(*at);
        }
        for (own, places) in &places {
            let Some(old) = old.get(own) else {
                continue;
            };
            for (at, own) in places.iter().zip(assigned(old, places.len())) {
                if let Some(name) = names.get_mut(*at) {
                    *name = own;
                }
            }
        }
        // Only nodes that equal none of before are compared by their key alone.
        open.retain(|at| !old.contains_key(&after.get(*at).and_then(group)));
        left.retain(|own| !places.contains_key(&group(own)));
    }
    names
}

/// The names of `count` equal nodes, which had the names `old`. Where that is open, a node that may have had no name stays
/// without one.
fn assigned(old: &[Option<usize>], count: usize) -> Vec<Option<usize>> {
    let equal = old.iter().all(|name| Some(name) == old.first());
    if old.len() != count && !equal && !old.iter().all(Option::is_some) {
        return vec![None; count];
    }
    let last = old.last().copied().flatten();
    let names = old.iter().copied().chain(std::iter::repeat(last));
    names.take(count).collect()
}

/// The name of a node, and its [`Print`] where that counts.
type Part = (Option<usize>, Option<Print>);

/// The nodes of `before` without one for each node of `after` that kept its name.
fn without_kept(before: &[Spot], after: &[Spot]) -> Vec<Spot> {
    let mut left = before.to_vec();
    let mut kept: Vec<Spot> = after.iter().filter(|own| own.name.is_some()).copied().collect();
    let parts: [fn(&Spot) -> Part; 2] = [|own| (own.name, Some(own.print())), |own| (own.name, None)];
    for part in parts {
        let mut counts: HashMap<_, usize> = HashMap::new();
        for own in &kept {
            *counts.entry(part(own)).or_default() += 1;
        }
        let mut met: HashMap<_, usize> = HashMap::new();
        left.retain(|own| {
            let count = counts.get_mut(&part(own)).filter(|count| **count > 0);
            count.is_none_or(|count| {
                *count -= 1;
                *met.entry(part(own)).or_default() += 1;
                false
            })
        });
        kept.retain(|own| {
            let count = met.get_mut(&part(own)).filter(|count| **count > 0);
            count.is_none_or(|count| {
                *count -= 1;
                false
            })
        });
    }
    left
}

struct Mend<'n> {
    names: HashMap<Key, Vec<Option<usize>>>,
    /// How many nodes of each key the walk has seen.
    places: HashMap<Key, usize>,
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
                if own.restored {
                    name_file(&mut include.data, RESTORED, 1);
                }
            }
        } else if let Some(key) = Key::of(n)
            && let Some(names) = self.names.get(&key)
        {
            let field = key.field();
            let at = self.places.entry(key).or_default();
            let name = names.get(*at).copied().flatten();
            *at += 1;
            if let (Some(name), Some(data)) = (name, data_mut(n)) {
                name_file(data, field, name);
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

fn data_mut(n: &mut Node) -> Option<&mut Option<Box<Value>>> {
    match n {
        Node::Link(x) => Some(&mut x.data),
        Node::Image(x) => Some(&mut x.data),
        Node::Abbreviation(x) => Some(&mut x.data),
        Node::FootnoteRef(x) => Some(&mut x.data),
        _ => None,
    }
}
