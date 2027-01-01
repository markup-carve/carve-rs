//! The files of the snippet copies of a view that is taken apart: each node that looks a key up names its file, since a
//! part of the view has neither the side tables nor the include around it (C2-N-092).

use super::matching::each_node;
use super::{AddrMap, Arena, Kept, Node, SlotMut, copy_scope, first_twin, owned, restore};
use crate::resolve::files::{INCLUDE, OWN, copy_number, name_file};

/// Names the files and numbers the includes of `view`, whose side tables are `kept`. False where no copy has a file of
/// its own.
pub(crate) fn name_copies(view: &mut owned::Document, kept: Kept) -> bool {
    if !kept.holds_copies() {
        return false;
    }
    let arena = Arena::new();
    let doc = view.in_arena_deep(&arena);
    let _guard = restore(doc.children, kept);
    let mut names = Names {
        arena: &arena,
        includes: numbers(doc.children),
    };
    if names.includes.is_empty() {
        return false;
    }
    for n in &mut *doc.children {
        names.walk(n, 0, None);
    }
    *view = doc.owned_deep(&arena);
    true
}

/// The number of each include, new where a transform gave none, by the address of its [`first_twin`].
fn numbers(nodes: &[Node<'_>]) -> AddrMap<usize, usize> {
    let mut found = Vec::new();
    each_node(nodes, &mut |n| {
        if matches!(n, Node::Include(_)) {
            found.push((first_twin(n.payload_addr()), copy_number(n.data(), INCLUDE)));
        }
    });
    let mut numbers: AddrMap<usize, usize> = found.iter().filter_map(|(at, number)| Some((*at, (*number)?))).collect();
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
}

impl<'a> Names<'a> {
    /// `around` is the file that holds the node, `named` that of the copy around it.
    fn walk(&mut self, n: &mut Node<'a>, around: usize, named: Option<usize>) {
        let own = copy_scope(n).map(|at| self.includes.get(&at).copied().unwrap_or(0));
        let named = own.filter(|own| named.is_some() || *own != around).or(named);
        if let Some(file) = named {
            self.name(n, OWN, file);
        }
        let (mut around, mut named) = (around, named);
        if matches!(n, Node::Include(_))
            && let Some(number) = self.includes.get(&first_twin(n.payload_addr())).copied()
        {
            self.name(n, INCLUDE, number);
            (around, named) = (number, None);
        }
        n.for_each_slot_mut(&mut |slot| match slot {
            SlotMut::List(list) => list.iter_mut().for_each(|c| self.walk(c, around, named)),
            SlotMut::One(c) => self.walk(c, around, named),
            SlotMut::Json(..) => {}
        });
    }

    /// Writes the number into `field` of a node that looks a key up or that includes a file, unless it has one.
    fn name(&self, n: &mut Node<'a>, field: &str, file: usize) {
        let data = match n {
            Node::Link(x) => &mut x.data,
            Node::Image(x) => &mut x.data,
            Node::Abbreviation(x) => &mut x.data,
            Node::FootnoteRef(x) => &mut x.data,
            Node::Include(x) if field == INCLUDE => &mut x.data,
            _ => return,
        };
        if copy_number(*data, field).is_none() {
            let mut named = data.map(|data| Box::new(data.clone()));
            name_file(&mut named, field, file);
            *data = named.map(|named| self.arena.json(*named));
        }
    }
}
