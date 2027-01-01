//! The file of each snippet copy, written into its nodes before the view leaves its arena (C2-N-092). The side tables go
//! by address, so a document transform, a fragment or a renderer that gets the nodes finds the file in them alone.

use super::files::{Key, Named, NamedFile};
use super::{AddrMap, Arena, Node, ast, copy_scope, first_twin, with_side};
use crate::ast::preorder::{View, WalkMut, visit, visit_mut};
use crate::resolve::files::{INCLUDE, OWN, copy_number, name_file};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Names the file on each node of a copy that looks a key up, where an include is involved, and numbers
/// the includes. An empty result leaves `doc` as it was.
pub(crate) fn name_copies<'a>(doc: &mut ast::Document<'a>, arena: &'a Arena) -> Named {
    if with_side(|side| side.is_none_or(|side| side.scope.is_empty())) {
        return Named::default();
    }
    let mut names = Names {
        arena,
        includes: numbers(doc.children),
        parents: BTreeMap::new(),
        named: BTreeSet::new(),
        keys: HashSet::new(),
    };
    if names.includes.is_empty() {
        return Named::default();
    }
    names.walk(doc.children);
    if names.named.is_empty() {
        return Named::default();
    }
    for file in names.named.clone() {
        let mut next = names.parents.get(&file).copied();
        while let Some(parent) = next.filter(|parent| *parent != 0 && names.named.insert(*parent)) {
            next = names.parents.get(&parent).copied();
        }
    }
    let mut named = Named::default();
    visit_mut(doc.children, View::All, |n| {
        names.record(n, &mut named);
        true
    });
    named
}

/// The number of each include, new where it has none, by the address of its [`first_twin`].
fn numbers(nodes: &[Node<'_>]) -> AddrMap<usize, usize> {
    let mut found = Vec::new();
    visit(nodes, View::All, |n| {
        if matches!(n, Node::Include(i) if i.children.is_some()) {
            found.push((first_twin(n.payload_addr()), copy_number(n.data(), INCLUDE)));
        }
        true
    });
    let known = found
        .iter()
        .filter_map(|(at, number)| Some((*at, (*number)?)));
    let mut numbers: AddrMap<usize, usize> = known.collect();
    let mut last = numbers.values().max().copied().unwrap_or(0);
    for (at, _) in found {
        numbers.entry(at).or_insert_with(|| {
            last += 1;
            last
        });
    }
    numbers
}

struct Names<'a> {
    arena: &'a Arena,
    includes: AddrMap<usize, usize>,
    /// The file around each include, by number.
    parents: BTreeMap<usize, usize>,
    /// The files that a copy names.
    named: BTreeSet<usize>,
    /// The keys that a copy looks up.
    keys: HashSet<Key>,
}

impl<'a> Names<'a> {
    fn walk(&mut self, nodes: &mut [Node<'a>]) {
        // The file that holds the node, and that of the copy around it.
        let mut walk = WalkMut::new(nodes, (0, None));
        while let Some((n, (around, named))) = walk.next() {
            let own = copy_scope(n).map(|at| self.includes.get(&at).copied().unwrap_or(0));
            // In the document alone a copy and the nodes beside it read the same file.
            let named = own.filter(|own| named.is_some() || (*own, around) != (0, 0)).or(named);
            if let Some(file) = named {
                self.name(n, file);
            }
            let inside = self.number(n).map_or((around, named), |number| {
                self.parents.entry(number).or_insert(around);
                (number, None)
            });
            walk.enter(n, View::All, &inside);
        }
    }

    fn number(&self, n: &Node<'_>) -> Option<usize> {
        let include = matches!(n, Node::Include(_)).then(|| first_twin(n.payload_addr()))?;
        self.includes.get(&include).copied()
    }

    fn name(&mut self, n: &mut Node<'a>, file: usize) {
        let Some(key) = Key::of_arena(n) else {
            return;
        };
        if copy_number(n.data(), OWN).is_none() {
            self.write(n, OWN, file);
        }
        self.named.insert(file);
        self.keys.insert(key);
    }

    fn write(&self, n: &mut Node<'a>, field: &str, file: usize) {
        let data = match n {
            Node::Link(x) => &mut x.data,
            Node::Image(x) => &mut x.data,
            Node::Abbreviation(x) => &mut x.data,
            Node::FootnoteRef(x) => &mut x.data,
            Node::Include(x) => &mut x.data,
            _ => return,
        };
        let mut named = data.map(|data| Box::new(data.clone()));
        name_file(&mut named, field, file);
        *data = named.map(|named| self.arena.json(*named));
    }

    /// Numbers the includes and keeps what [`Named`] needs to find the files again.
    fn record(&self, n: &mut Node<'a>, out: &mut Named) {
        if let Some(number) = self.number(n) {
            if copy_number(n.data(), INCLUDE).is_none() {
                self.write(n, INCLUDE, number);
            }
            if self.named.contains(&number)
                && let Node::Include(include) = n
            {
                let parent = self.parents.get(&number).copied().unwrap_or(0);
                out.add(number, || NamedFile::of(include, parent, self.arena));
            }
        } else if let Some(key) = Key::of_arena(n)
            && self.keys.contains(&key)
        {
            out.look_up(key, copy_number(n.data(), OWN));
        }
    }
}
