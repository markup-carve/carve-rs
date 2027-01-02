//! The blocks of expanded includes in their place (C2-N-075), and the file each of them stands in.

use super::Value;
use super::compare::address;
use super::copies::file_number;
use super::fragment_context::{FragmentContext, Names, fragment_base};
use crate::resolve::files::INCLUDE;
use crate::view::JsonTree;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};

pub(super) fn is_include<T: JsonTree>(node: &T) -> bool {
    node.field("type").and_then(T::string) == Some("include")
}

/// The blocks of an expanded include, `None` for any other node.
pub(super) fn included_blocks<T: JsonTree>(node: &T) -> Option<&[T]> {
    let children = || node.field("children").and_then(T::items);
    is_include(node).then(children).flatten()
}

/// Whether the JSON text of a tree holds an include.
pub(super) fn any_in(tree: &str) -> bool {
    tree.contains(r#""type":"include""#)
}

/// Blocks in document order, those of an expanded include in its place.
pub(super) struct InPlace<'a, T> {
    open: Vec<std::slice::Iter<'a, T>>,
}

impl<'a, T: JsonTree> Iterator for InPlace<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            let Some(node) = self.open.last_mut()?.next() else {
                self.open.pop();
                continue;
            };
            match included_blocks(node) {
                Some(blocks) => self.open.push(blocks.iter()),
                None => return Some(node),
            }
        }
    }
}

pub(super) fn in_place<T: JsonTree>(nodes: &[T]) -> InPlace<'_, T> {
    InPlace {
        open: vec![nodes.iter()],
    }
}

/// The expanded includes of `tree`, each before those in it.
pub(super) fn expanded_includes<T: JsonTree>(tree: &T) -> Vec<&T> {
    let mut found = Vec::new();
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        found.extend(Some(node).filter(|node| included_blocks(*node).is_some()));
        pending.extend(parts(node).into_iter().rev());
    }
    found
}

/// The lists and objects directly in `node`.
fn parts<T: JsonTree>(node: &T) -> Vec<&T> {
    let items = node.items().into_iter().flatten();
    let fields = node.entries().into_iter().flatten();
    let all = items.chain(fields.map(|(_, value)| value));
    all.filter(|part| part.items().is_some() || part.entries().is_some())
        .collect()
}

/// An included file: the include that reads it, with its definitions, and the file around it.
struct File {
    context: FragmentContext,
    /// The number that a copy names the include by.
    number: Option<usize>,
    around: Option<usize>,
}

/// The included files of one tree.
#[derive(Default)]
pub(super) struct Files {
    /// In document order, as the definitions that differ are found by the place of their file.
    list: Vec<File>,
    /// The file of each block that stands directly in an expanded include, by address.
    of: HashMap<usize, usize>,
    /// The file of each number.
    numbered: HashMap<usize, usize>,
    /// The file of the paired block whose parts are compared now.
    current: Cell<Option<usize>>,
}

impl Files {
    /// The files of `tree`, which has none unless `has_files`.
    pub(super) fn of(tree: &Value, has_files: bool) -> Self {
        let mut files = Self::default();
        let mut pending: Vec<_> = has_files.then_some((tree, None)).into_iter().collect();
        while let Some((node, around)) = pending.pop() {
            let mut inside = around;
            if let Some(blocks) = included_blocks(node) {
                let file = files.list.len();
                inside = Some(file);
                files
                    .of
                    .extend(blocks.iter().map(|block| (address(block), file)));
                let number = node
                    .field("data")
                    .and_then(|data| file_number(data, INCLUDE));
                if let Some(number) = number {
                    files.numbered.entry(number).or_insert(file);
                }
                files.list.push(File {
                    context: FragmentContext::new(fragment_base(node)),
                    number,
                    around,
                });
            }
            let parts = parts(node).into_iter().rev();
            pending.extend(parts.map(|part| (part, inside)));
        }
        files
    }

    /// Whether `node` stands directly in an expanded include.
    pub(super) fn holds<T: JsonTree>(&self, node: &T) -> bool {
        self.of.contains_key(&address(node))
    }

    fn file<T: JsonTree>(&self, node: &T) -> Option<usize> {
        let own = self.of.get(&address(node)).copied();
        own.or_else(|| self.current.get())
    }

    /// The places of the file `at` and those around it.
    fn outward(&self, at: Option<usize>) -> impl Iterator<Item = usize> {
        std::iter::successors(at, |at| self.list.get(*at)?.around)
    }

    /// The places of the file with `number` and those around it.
    pub(super) fn named(&self, number: usize) -> impl Iterator<Item = usize> {
        self.outward(self.numbered.get(&number).copied())
    }

    /// The includes with the files at `places`, each in the one around it, with the definitions that `part` reads there.
    fn includes(&self, places: &BTreeSet<usize>, part: &Value) -> Vec<Value> {
        let mut names = Names::default();
        names.collect(part);
        let mut inside: HashMap<Option<usize>, Vec<Value>> = HashMap::new();
        // A file stands behind the one around it.
        for at in places.iter().rev() {
            if let Some(file) = self.list.get(*at) {
                let blocks = inside.remove(&Some(*at)).unwrap_or_default();
                let include = file.context.holding(&names, blocks);
                inside.entry(file.around).or_default().push(include);
            }
        }
        inside.remove(&None).unwrap_or_default()
    }

    /// The document of `base` with `part`, which stands for `node`, inside the includes that `node` came from, so that
    /// it resolves in the scope of its file (C2-N-054). Behind it stand the other includes of `named`, with the
    /// definitions that the copies in `part` read there (C2-N-092). `authored` holds them where the profile wrote the
    /// includes as text.
    pub(super) fn view<T: JsonTree>(
        &self,
        base: &FragmentContext,
        authored: &Self,
        node: &T,
        part: Value,
        named: &[usize],
    ) -> Value {
        let own = self.file(node);
        let chain = || self.outward(own).filter_map(|at| self.list.get(at));
        let numbers: Vec<_> = chain().filter_map(|file| file.number).collect();
        let mut others = BTreeSet::new();
        for number in named.iter().filter(|number| !numbers.contains(number)) {
            let places = authored.named(*number);
            places.take_while(|at| others.insert(*at)).for_each(drop);
        }
        let others = if others.is_empty() {
            Vec::new()
        } else {
            authored.includes(&others, &part)
        };
        let wrapped = chain().fold(part, |inside, file| file.context.around(inside));
        let mut view = base.around(wrapped);
        if let Some(blocks) = view.get_mut("children").and_then(|one| one.as_array_mut()) {
            blocks.extend(others);
        }
        view
    }

    /// Runs `body` with the parts of `block` read in the file of `block`.
    pub(super) fn within<N: JsonTree, T>(&self, block: &N, body: impl FnOnce() -> T) -> T {
        let outer = self.current.replace(self.file(block));
        let out = body();
        self.current.set(outer);
        out
    }
}
