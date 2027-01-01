//! The file of each snippet copy, written into its nodes before the view leaves its arena (C2-N-092). The side tables go
//! by address, so a document transform, a fragment or a renderer that gets the nodes finds the file in them alone.

use super::{AddrMap, Arena, Node, ast, copy_scope, first_twin, with_side};
use crate::ast::preorder::{View, WalkMut, visit, visit_mut};
use crate::resolve::files::{INCLUDE, OWN, copy_number, name_file};

/// Names the file on each node of a copy that looks a key up, and numbers the includes. False for a view without an include
/// or such a node, which stays as it was.
pub(crate) fn name_copies<'a>(doc: &mut ast::Document<'a>, arena: &'a Arena) -> bool {
    if with_side(|side| side.is_none_or(|side| side.scope.is_empty())) {
        return false;
    }
    let mut names = Names {
        arena,
        includes: numbers(doc.children),
        any: false,
    };
    if names.includes.is_empty() {
        return false;
    }
    names.walk(doc.children);
    if names.any {
        visit_mut(doc.children, View::All, |n| {
            if let Some(number) = names.number(n).filter(|_| copy_number(n.data(), INCLUDE).is_none()) {
                names.write(n, INCLUDE, number);
            }
            true
        });
    }
    names.any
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
    /// Whether a node has a name.
    any: bool,
}

impl<'a> Names<'a> {
    fn walk(&mut self, nodes: &mut [Node<'a>]) {
        // The file of the copy around the nodes.
        let mut walk = WalkMut::new(nodes, None);
        while let Some((n, around)) = walk.next() {
            let own = copy_scope(n).map(|at| self.includes.get(&at).copied().unwrap_or(0));
            let file = own.or(around);
            if let Some(file) = file {
                self.name(n, file);
            }
            let inside = file.filter(|_| self.number(n).is_none());
            walk.enter(n, View::All, &inside);
        }
    }

    fn number(&self, n: &Node<'_>) -> Option<usize> {
        let include = matches!(n, Node::Include(_)).then(|| first_twin(n.payload_addr()))?;
        self.includes.get(&include).copied()
    }

    fn name(&mut self, n: &mut Node<'a>, file: usize) {
        let looks_up = match n {
            Node::Link(x) => x.key.is_some(),
            Node::Image(x) => x.key.is_some(),
            Node::Abbreviation(_) | Node::FootnoteRef(_) => true,
            _ => false,
        };
        if looks_up {
            if copy_number(n.data(), OWN).is_none() {
                self.write(n, OWN, file);
            }
            self.any = true;
        }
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
}
