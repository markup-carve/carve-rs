//! What the file names in the nodes of a view mean, to give a view that a document transform returns what it lost of them
//! (C2-N-092). A transform can remove an include, its number or the name in a node.

use super::{Arena, ast};
use crate::ast::owned::{Document, Include, Node, SlotMut, to_value};
use crate::resolve::files::{INCLUDE, OWN, copy_number, name_file};
use std::collections::btree_map::{BTreeMap, Entry};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The kind of a node that looks a key up, with the key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Key(u8, String);

impl Key {
    pub(super) fn of_arena(n: &ast::Node<'_>) -> Option<Self> {
        let (kind, key) = match n {
            ast::Node::Link(x) => (0, x.key?),
            ast::Node::Image(x) => (1, x.key?),
            ast::Node::Abbreviation(x) => (2, x.key),
            ast::Node::FootnoteRef(x) => (3, x.key),
            _ => return None,
        };
        Some(Self(kind, key.to_string()))
    }

    fn of(n: &Node) -> Option<Self> {
        let (kind, key) = match n {
            Node::Link(x) => (0, x.key.as_deref()?),
            Node::Image(x) => (1, x.key.as_deref()?),
            Node::Abbreviation(x) => (2, &*x.key),
            Node::FootnoteRef(x) => (3, &*x.key),
            _ => return None,
        };
        Some(Self(kind, key.to_string()))
    }
}

/// An included file that a copy names, or that holds the include of one.
#[derive(Debug, Clone)]
pub(super) struct NamedFile {
    /// The number of the file around it, 0 for the document.
    parent: usize,
    /// The include, with only the definitions of its file.
    include: Include,
}

impl NamedFile {
    pub(super) fn of(include: &ast::Include<'_>, parent: usize, arena: &Arena) -> Option<Self> {
        let children = include.children.as_deref().unwrap_or_default().iter();
        let definitions = children.filter(|n| {
            matches!(
                n,
                ast::Node::LinkReferenceDefinition(_) | ast::Node::AbbreviationDef(_) | ast::Node::Footnote(_)
            )
        });
        let bare = arena.alloc(ast::Include {
            children: Some(&mut []),
            data: include.data,
            file: include.file,
            options: include.options,
            path: include.path,
            pos: include.pos,
            ..ast::Include::default()
        });
        let Node::Include(mut include) = ast::Node::Include(bare).owned_in(arena) else {
            return None;
        };
        include.children = Some(definitions.map(|n| n.owned_in(arena)).collect());
        Some(Self { parent, include: *include })
    }

    fn of_owned(include: &Include, parent: usize) -> Self {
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

/// The files that the names in a view mean, and the nodes that have one.
#[derive(Debug, Default, Clone)]
pub(crate) struct Named {
    files: BTreeMap<usize, NamedFile>,
    /// The name of each node that looks up a key some copy looks up, in the order of the walk.
    keys: HashMap<Key, Vec<Option<usize>>>,
}

impl Named {
    pub(crate) fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.files.is_empty()
    }

    /// Keeps the files with the numbers `named`, which a transform wrote into `view`, and those around them.
    pub(super) fn keep(&mut self, view: &Document, mut named: BTreeSet<usize>) {
        named.retain(|number| *number != 0 && !self.files.contains_key(number));
        if named.is_empty() {
            return;
        }
        let mut includes = HashMap::new();
        for n in &view.children {
            numbered_includes(n, 0, &mut includes);
        }
        let mut open: Vec<_> = named.into_iter().collect();
        while let Some(number) = open.pop() {
            let Some((include, parent)) = includes.remove(&number) else {
                continue;
            };
            self.add(number, || Some(NamedFile::of_owned(include, parent)));
            open.push(parent);
        }
    }

    pub(super) fn add(&mut self, number: usize, file: impl FnOnce() -> Option<NamedFile>) {
        if let Entry::Vacant(entry) = self.files.entry(number)
            && let Some(file) = file()
        {
            entry.insert(file);
        }
    }

    pub(super) fn look_up(&mut self, key: Key, name: Option<usize>) {
        self.keys.entry(key).or_default().push(name);
    }

    /// Gives the names back that a transform took from `doc`. Changes nothing where none is gone.
    pub(crate) fn mend(&self, doc: &mut Document) {
        if self.is_empty() {
            return;
        }
        let mut found = Found::default();
        for n in &mut doc.children {
            found.read(n, self);
        }
        let renamed = self.renamed(&found);
        let mut missing: Vec<_> = self.files.keys().filter(|number| !found.numbers.contains(number)).collect();
        if missing.is_empty() && renamed.is_empty() {
            return;
        }
        let free = self.numbered(&missing, &found);
        missing.retain(|number| !free.values().flatten().any(|taken| taken == *number));
        let mut mend = Mend {
            renamed,
            free,
            places: HashMap::new(),
        };
        for n in &mut doc.children {
            mend.node(n);
        }
        if !missing.is_empty() {
            self.add_files(doc, &missing);
        }
    }

    /// The names for the nodes of each key that lost them all: in the same order where as many nodes are left, else the
    /// one that all had.
    fn renamed(&self, found: &Found) -> HashMap<Key, Vec<Option<usize>>> {
        let lost = self.keys.iter().filter_map(|(key, names)| {
            let left = *found.unnamed.get(key)?;
            if found.named.contains(key) || names.iter().all(Option::is_none) {
                return None;
            }
            let equal = names.iter().all(|name| Some(name) == names.first());
            (equal || names.len() == left).then(|| (key.clone(), names.clone()))
        });
        lost.collect()
    }

    /// The `missing` numbers for the includes without one, by what both are. Equal includes read the same definitions.
    fn numbered(&self, missing: &[&usize], found: &Found) -> HashMap<String, Vec<usize>> {
        let mut free: HashMap<String, Vec<usize>> = HashMap::new();
        for number in missing {
            let Some(file) = self.files.get(number) else {
                continue;
            };
            let exact = identity(&file.include, true);
            let any = identity(&file.include, false);
            let own = [exact, any].into_iter().find(|own| found.free.contains(own));
            if let Some(own) = own {
                free.entry(own).or_default().push(**number);
            }
        }
        free
    }

    /// Adds each of the `missing` files where its include stood, with only its definitions, which write nothing.
    fn add_files(&self, doc: &mut Document, missing: &[&usize]) {
        let mut notes = Notes::default();
        notes.list(0, &doc.children);
        for n in &mut doc.children {
            notes.node(n);
        }
        let mut inside: HashMap<usize, Vec<Node>> = HashMap::new();
        for number in missing.iter().rev() {
            let Some(file) = self.files.get(number) else {
                continue;
            };
            let mut include = file.include.clone();
            let mut children: Vec<_> = include.children.take().into_iter().flatten().collect();
            children.retain(|n| !matches!(n, Node::Footnote(_)) || !self.moved_out(n, file, &notes));
            children.extend(inside.remove(*number).unwrap_or_default());
            include.children = Some(children.into());
            inside.entry(file.parent).or_default().push(Node::Include(Box::new(include)));
        }
        let top = inside.remove(&0);
        for n in &mut doc.children {
            add_inside(n, &inside);
        }
        doc.children.extend(top.into_iter().flatten());
    }

    /// Whether a file around `file` holds the note, as where a transform put the blocks of an include in its place.
    fn moved_out(&self, note: &Node, file: &NamedFile, notes: &Notes) -> bool {
        let Ok(note) = to_value(note).map(|note| note.to_string()) else {
            return false;
        };
        let parents = std::iter::successors(Some(file.parent), |parent| {
            self.files.get(parent).map(|file| file.parent)
        });
        parents.into_iter().any(|file| notes.0.contains(&(file, note.clone())))
    }
}

/// What a view still has of the names.
#[derive(Default)]
struct Found {
    numbers: HashSet<usize>,
    /// The [`identity`] of each expanded include without a number, with its position and without.
    free: HashSet<String>,
    named: HashSet<Key>,
    unnamed: HashMap<Key, usize>,
}

impl Found {
    fn read(&mut self, n: &mut Node, all: &Named) {
        if let Node::Include(include) = n
            && include.children.is_some()
        {
            match copy_number(include.data.as_deref(), INCLUDE) {
                Some(number) => {
                    self.numbers.insert(number);
                }
                None => self.free.extend([true, false].map(|place| identity(include, place))),
            }
        } else if let Some(key) = Key::of(n).filter(|key| all.keys.contains_key(key)) {
            if copy_number(n.data(), OWN).is_some() {
                self.named.insert(key);
            } else {
                *self.unnamed.entry(key).or_default() += 1;
            }
        }
        each_child(n, &mut |c| self.read(c, all));
    }
}

/// What tells an include from others: its file, path and options, with its position where `place` is set.
fn identity(include: &Include, place: bool) -> String {
    let options = include.options.as_ref().map(serde_json::to_string);
    let pos = include.pos.as_ref().filter(|_| place).map(|pos| (pos.start_offset, pos.end_offset));
    format!("{:?}", (&include.file, &include.path, options.and_then(Result::ok), pos))
}

/// The expanded includes below `n` by number, each with the number of the file around it.
fn numbered_includes<'n>(n: &'n Node, mut around: usize, out: &mut HashMap<usize, (&'n Include, usize)>) {
    if let Node::Include(include) = n
        && let Some(number) = copy_number(include.data.as_deref(), INCLUDE)
    {
        out.entry(number).or_insert((include, around));
        around = number;
    }
    n.lend_children(&mut |c| numbered_includes(c, around, out));
    let slots = match n {
        Node::BlockExtension(x) => x.slots.as_ref(),
        Node::InlineExtension(x) => x.slots.as_ref(),
        _ => None,
    };
    for c in slots.into_iter().flat_map(|slots| slots.iter()).flat_map(|slot| slot.nodes.iter()) {
        numbered_includes(c, around, out);
    }
}

struct Mend {
    renamed: HashMap<Key, Vec<Option<usize>>>,
    free: HashMap<String, Vec<usize>>,
    /// How many nodes of each key and includes of each identity the walk has seen.
    places: HashMap<Place, usize>,
}

#[derive(PartialEq, Eq, Hash)]
enum Place {
    Key(Key),
    Include(String),
}

impl Mend {
    fn node(&mut self, n: &mut Node) {
        if let Node::Include(include) = n {
            if let Some(number) = self.number(include) {
                name_file(&mut include.data, INCLUDE, number);
            }
        } else if let Some(key) = Key::of(n)
            && let Some(names) = self.renamed.get(&key)
        {
            let at = self.places.entry(Place::Key(key)).or_default();
            let name = names.get(*at % names.len()).copied().flatten();
            *at += 1;
            if let (Some(name), Some(data)) = (name, data_mut(n)) {
                name_file(data, OWN, name);
            }
        }
        each_child(n, &mut |c| self.node(c));
    }

    /// An include can stand in the slot and in the fallback of a claimed body, so the numbers start again at the end.
    fn number(&mut self, include: &Include) -> Option<usize> {
        if self.free.is_empty() || include.children.is_none() || copy_number(include.data.as_deref(), INCLUDE).is_some()
        {
            return None;
        }
        let own = [true, false].map(|place| identity(include, place));
        let own = own.into_iter().find(|own| self.free.contains_key(own))?;
        let numbers = self.free.get(&own)?;
        let at = self.places.entry(Place::Include(own)).or_default();
        *at += 1;
        numbers.get((*at - 1) % numbers.len()).copied()
    }
}

/// The notes that stand directly in each file that has a number, as JSON.
#[derive(Default)]
struct Notes(HashSet<(usize, String)>);

impl Notes {
    fn node(&mut self, n: &mut Node) {
        if let Node::Include(include) = n
            && let Some(number) = copy_number(include.data.as_deref(), INCLUDE)
        {
            self.list(number, include.children.iter().flatten());
        }
        each_child(n, &mut |c| self.node(c));
    }

    fn list<'n>(&mut self, file: usize, nodes: impl IntoIterator<Item = &'n Node>) {
        let notes = nodes.into_iter().filter(|n| matches!(n, Node::Footnote(_)));
        let notes = notes.filter_map(|n| to_value(n).ok());
        self.0.extend(notes.map(|note| (file, note.to_string())));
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
    each_child(n, &mut |c| add_inside(c, inside));
}

fn data_mut(n: &mut Node) -> Option<&mut Option<Box<serde_json::Value>>> {
    match n {
        Node::Link(x) => Some(&mut x.data),
        Node::Image(x) => Some(&mut x.data),
        Node::Abbreviation(x) => Some(&mut x.data),
        Node::FootnoteRef(x) => Some(&mut x.data),
        _ => None,
    }
}

fn each_child(n: &mut Node, f: &mut dyn FnMut(&mut Node)) {
    n.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(list) => list.iter_mut().for_each(&mut *f),
        SlotMut::One(c) => f(c),
        _ => {}
    });
}
