//! C2-H-215: the carriers of a document view whose blocks render one by one. Each node of the view names its entry in a
//! field that a copy of the node keeps and [`plain`] leaves out before a reader of the tree sees it.

use super::{Budget, Carrier, Node, SIDE, Side, with_side};
use crate::ast::owned::Document;
use crate::ast::preorder::{self, View};
use crate::view::{JsonTree, V};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The field of a view node with the number of its entry in [`Carriers`].
pub(crate) const FIELD: &str = "snippetCarrier";

/// The file that the definition of a copy stands in (C2-N-092).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Scope {
    Document,
    /// The include with this entry.
    Include(usize),
}

#[derive(Debug, Default)]
struct Entry {
    carrier: Option<Carrier>,
    mark: Option<usize>,
    scope: Option<Scope>,
    /// The place of an include among the includes of its tree.
    place: usize,
}

/// What the nodes of one view carry, and the budget that the expansion left.
#[derive(Debug)]
pub(crate) struct Carriers {
    entries: Vec<Entry>,
    budget: Option<Budget>,
}

/// The carriers of a view, and the nodes of one fragment that have an entry, by their number in document order.
pub(crate) struct Fragment {
    carriers: Rc<Carriers>,
    nodes: HashMap<usize, usize>,
    scopes_only: bool,
}

thread_local! {
    static FRAGMENT: RefCell<Option<Fragment>> = const { RefCell::new(None) };
}

/// Whether `nodes` hold an expanded include, so that a copy can read another file than its use.
pub(crate) fn has_files(nodes: &[Node<'_>]) -> bool {
    preorder::any(nodes, View::All, |node| {
        matches!(node, Node::Include(include) if include.children.is_some())
    })
}

/// The entries of a view while its nodes enter.
struct Entering<'s> {
    side: &'s Side,
    scopes_only: bool,
    /// The entry of each include whose definitions have copies, by address.
    includes: HashMap<usize, usize>,
    /// The entry of the nodes that carry a scope and nothing else.
    scoped: HashMap<Scope, usize>,
    entries: Vec<Entry>,
}

impl Entering<'_> {
    /// Gives each include that a copy reads an entry, before the copies name it.
    fn includes(&mut self, nodes: &[Node<'_>]) {
        let named: HashSet<usize> = self.side.scope.values().copied().collect();
        let mut place = 0;
        preorder::visit(nodes, View::All, |node| {
            let at = node.payload_addr();
            if matches!(node, Node::Include(_)) {
                place += 1;
                if named.contains(&at) {
                    self.includes.insert(at, self.entries.len());
                    self.entries.push(Entry {
                        place,
                        ..Entry::default()
                    });
                }
            }
            true
        });
    }

    /// The scope of the copy that starts at `node`.
    fn scope(&self, node: &Node<'_>) -> Option<Scope> {
        let include = *self.side.scope.get(&node.payload_addr())?;
        let entry = self.includes.get(&include).copied();
        Some(entry.map_or(Scope::Document, Scope::Include))
    }

    fn entry(&mut self, node: &Node<'_>, scope: Option<Scope>) -> Option<usize> {
        let at = node.payload_addr();
        if let Some(include) = self.includes.get(&at) {
            return Some(*include);
        }
        let carrier = self.side.carriers.get(&at).filter(|_| !self.scopes_only);
        let mark = self.side.marks.get(&at).filter(|_| !self.scopes_only);
        let next = self.entries.len();
        if carrier.is_none() && mark.is_none() {
            let known = *self.scoped.entry(scope?).or_insert(next);
            if known != next {
                return Some(known);
            }
        }
        self.entries.push(Entry {
            carrier: carrier.cloned(),
            mark: mark.copied(),
            scope,
            ..Entry::default()
        });
        Some(next)
    }
}

impl Carriers {
    /// Enters the carriers of the running expansion into `view`, the JSON of `nodes`: under `scopes_only` the files
    /// that the copies read, without the carriers of `roundtrip`.
    pub(crate) fn enter<'a>(
        nodes: &'a [Node<'a>],
        view: &mut Value,
        scopes_only: bool,
    ) -> Option<Rc<Self>> {
        with_side(|side| {
            let side = side?;
            let mut entering = Entering {
                side,
                scopes_only,
                includes: HashMap::new(),
                scoped: HashMap::new(),
                entries: Vec::new(),
            };
            let has_files = has_files(nodes);
            if has_files {
                entering.includes(nodes);
            }
            let mut open = vec![(V::Nodes(nodes), view.get_mut("children")?, None)];
            while let Some((from, to, mut scope)) = open.pop() {
                if to.is_array() {
                    if let (V::Nodes(nodes), Some(items)) = (from, to.as_array_mut()) {
                        let pairs = nodes.iter().map(V::Node).zip(items);
                        open.extend(pairs.map(|(from, to)| (from, to, scope)));
                    }
                } else if let Some(fields) = to.as_object_mut() {
                    if let V::Node(node) = from {
                        scope = entering.scope(node).filter(|_| has_files).or(scope);
                        if let Some(entry) = entering.entry(node, scope) {
                            fields.insert(FIELD.into(), entry.into());
                        }
                        // The blocks of an included file read that file.
                        scope = scope.filter(|_| !matches!(node, Node::Include(_)));
                    }
                    let below = fields.iter_mut();
                    open.extend(
                        below.filter_map(|(key, value)| Some((from.get(key)?, value, scope))),
                    );
                }
            }
            let entries = entering.entries;
            (!entries.is_empty()).then(|| {
                Rc::new(Self {
                    entries,
                    budget: side.budget,
                })
            })
        })
    }

    /// The entries of the includes whose definitions the copies in `part` read.
    pub(crate) fn scopes<T: JsonTree>(&self, part: &T) -> Vec<usize> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut open = vec![part];
        while let Some(value) = open.pop() {
            let entry = entry_of(value).and_then(|entry| self.entries.get(entry));
            if let Some(Scope::Include(include)) = entry.and_then(|entry| entry.scope)
                && seen.insert(include)
            {
                found.push(include);
            }
            open.extend(value.items().into_iter().flatten());
            open.extend(value.entries().into_iter().flatten().map(|(_, value)| value));
        }
        found
    }

    /// The places of the includes of [`Self::scopes`], which the two sides of a diff can compare.
    pub(crate) fn places<T: JsonTree>(&self, part: &T) -> Vec<usize> {
        let scopes = self.scopes(part).into_iter();
        scopes.filter_map(|scope| Some(self.entries.get(scope)?.place)).collect()
    }

    /// The nodes of `tree`, the tree of `view`, that have an entry here: under `scopes_only` for the file they read only.
    pub(crate) fn fragment(self: &Rc<Self>, view: &Value, tree: &Document, scopes_only: bool) -> Fragment {
        let arena = crate::Arena::new();
        let doc = tree.in_arena_deep(&arena);
        let nodes: &[Node<'_>] = doc.children;
        let top = view.get("children");
        let mut open: Vec<_> = top.map(|top| (V::Nodes(nodes), top)).into_iter().collect();
        let mut entries = HashMap::new();
        while let Some((from, to)) = open.pop() {
            if let Some(items) = to.as_array() {
                if let V::Nodes(nodes) = from {
                    open.extend(nodes.iter().map(V::Node).zip(items));
                }
            } else if let Some(fields) = to.as_object() {
                if let (V::Node(node), Some(entry)) = (from, entry_of(to)) {
                    entries.insert(node.payload_addr(), entry);
                }
                let below = fields.iter();
                open.extend(below.filter_map(|(key, value)| Some((from.get(key)?, value))));
            }
        }
        let mut found = HashMap::new();
        number(nodes, |number, node| {
            found.extend(entries.get(&node.payload_addr()).map(|entry| (number, *entry)));
        });
        Fragment {
            carriers: self.clone(),
            nodes: found,
            scopes_only,
        }
    }
}

/// The number of the entry of `node`.
pub(crate) fn entry_of<T: JsonTree>(node: &T) -> Option<usize> {
    usize::try_from(node.field(FIELD)?.view().as_u64()?).ok()
}

/// A copy of `view` without its entries.
pub(crate) fn plain(view: &Value) -> Value {
    if let Some(items) = view.as_array() {
        items.iter().map(plain).collect()
    } else if let Some(fields) = view.as_object() {
        let kept = fields.iter().filter(|(key, _)| *key != FIELD);
        kept.map(|(key, value)| (key.clone(), plain(value)))
            .collect()
    } else {
        view.clone()
    }
}

/// Visits every node with its number in document order, which every arena copy of a tree shares.
fn number<'a>(nodes: &[Node<'a>], mut visit: impl FnMut(usize, &Node<'a>)) {
    let mut count = 0;
    preorder::visit(nodes, View::All, |node| {
        visit(count, node);
        count += 1;
        true
    });
}

/// Runs `run`, which renders the tree of `fragment`, with the carriers of its nodes.
pub(crate) fn scope<T>(fragment: Option<Fragment>, run: impl FnOnce() -> T) -> T {
    let _restore = crate::scoped::replace(&FRAGMENT, fragment);
    run()
}

/// The entries of the nodes of the fragment in scope, by address, before its expansion moves them.
pub(crate) fn find(nodes: &[Node<'_>]) -> Option<Vec<(usize, usize)>> {
    FRAGMENT.with_borrow(|fragment| {
        let fragment = fragment.as_ref().filter(|fragment| !fragment.nodes.is_empty())?;
        let mut found = Vec::new();
        number(nodes, |number, node| {
            let entry = fragment.nodes.get(&number);
            found.extend(entry.map(|entry| (node.payload_addr(), *entry)));
        });
        Some(found)
    })
}

/// Adds the carriers of `found` to the side tables of the running render, whose guard the caller holds.
pub(crate) fn give(found: &[(usize, usize)]) {
    FRAGMENT.with_borrow(|fragment| {
        let Some(Fragment { carriers, scopes_only, .. }) = fragment else { return };
        SIDE.with_borrow_mut(|side| {
            let side = side.get_or_insert_default();
            side.budget = side.budget.or(carriers.budget);
            let at: HashMap<_, _> = found.iter().map(|(at, entry)| (*entry, *at)).collect();
            for (node, entry) in found {
                let Some(entry) = carriers.entries.get(*entry) else { continue };
                if !scopes_only {
                    let carrier = entry.carrier.clone();
                    side.carriers.extend(carrier.map(|carrier| (*node, carrier)));
                    side.marks.extend(entry.mark.map(|mark| (*node, mark)));
                }
                let file = entry.scope.and_then(|scope| match scope {
                    Scope::Document => Some(0),
                    Scope::Include(include) => at.get(&include).copied(),
                });
                side.scope.extend(file.map(|file| (*node, file)));
            }
        });
    });
}
