//! C2-H-215: the carriers of a document view whose blocks render one by one. Each node of the view names its entry in a
//! field that a copy of the node keeps and [`plain`] leaves out before a reader of the tree sees it.

use super::{Budget, Carrier, Node, SIDE, with_side};
use crate::ast::owned::Document;
use crate::ast::preorder::{self, View};
use crate::view::{JsonTree, V};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The field of a view node with the number of its entry in [`Carriers`].
pub(crate) const FIELD: &str = "snippetCarrier";

#[derive(Debug)]
struct Entry {
    carrier: Option<Carrier>,
    mark: Option<usize>,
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
}

thread_local! {
    static FRAGMENT: RefCell<Option<Fragment>> = const { RefCell::new(None) };
}

impl Carriers {
    /// Enters the carriers of the running expansion into `view`, the JSON of `nodes`.
    pub(crate) fn enter<'a>(nodes: &'a [Node<'a>], view: &mut Value) -> Option<Rc<Self>> {
        with_side(|side| {
            let side = side?;
            let mut entries = Vec::new();
            let mut open = vec![(V::Nodes(nodes), view.get_mut("children")?)];
            while let Some((from, to)) = open.pop() {
                if to.is_array() {
                    if let (V::Nodes(nodes), Some(items)) = (from, to.as_array_mut()) {
                        open.extend(nodes.iter().map(V::Node).zip(items));
                    }
                } else if let Some(fields) = to.as_object_mut() {
                    if let V::Node(node) = from {
                        let at = node.payload_addr();
                        let carrier = side.carriers.get(&at).cloned();
                        let mark = side.marks.get(&at).copied();
                        if carrier.is_some() || mark.is_some() {
                            fields.insert(FIELD.into(), entries.len().into());
                            entries.push(Entry { carrier, mark });
                        }
                    }
                    let below = fields.iter_mut();
                    open.extend(below.filter_map(|(key, value)| Some((from.get(key)?, value))));
                }
            }
            (!entries.is_empty()).then(|| {
                Rc::new(Self {
                    entries,
                    budget: side.budget,
                })
            })
        })
    }

    /// The nodes of `tree`, the tree of `view`, that have an entry here.
    pub(crate) fn fragment(self: &Rc<Self>, view: &Value, tree: &Document) -> Fragment {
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
        }
    }
}

/// The number of the entry of `node`.
fn entry_of<T: JsonTree>(node: &T) -> Option<usize> {
    usize::try_from(node.field(FIELD)?.view().as_u64()?).ok()
}

/// Whether the field `key` of a node holds values of the host, which can have the field names of a node.
pub(crate) fn is_host_field(key: &str) -> bool {
    matches!(key, "props" | "payload" | "data")
}

/// A copy of `view` without its entries.
pub(crate) fn plain(view: &Value) -> Value {
    if let Some(items) = view.as_array() {
        items.iter().map(plain).collect()
    } else if let Some(fields) = view.as_object() {
        let node = fields.get("type").and_then(|ty| ty.as_str()).is_some();
        let kept = fields.iter().filter(|(key, _)| *key != FIELD);
        kept.map(|(key, value)| {
            let host = node && is_host_field(key);
            let value = if host { value.clone() } else { plain(value) };
            (key.clone(), value)
        })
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
        let Some(Fragment { carriers, .. }) = fragment else { return };
        SIDE.with_borrow_mut(|side| {
            let side = side.get_or_insert_default();
            side.budget = side.budget.or(carriers.budget);
            for (node, entry) in found {
                let Some(entry) = carriers.entries.get(*entry) else { continue };
                let carrier = entry.carrier.clone();
                side.carriers.extend(carrier.map(|carrier| (*node, carrier)));
                side.marks.extend(entry.mark.map(|mark| (*node, mark)));
            }
        });
    });
}
