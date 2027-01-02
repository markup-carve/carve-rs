//! Where the content a renderer returned stands in its extension node, for the
//! paths of the losses the core reported in it (C2-H-205, C2-A-173).

use super::Content;
use crate::ast::Node;
use crate::ast::identity::Identity;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, lists_equal, trees_equal};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(PartialEq, Eq, Hash)]
enum Key<'t> {
    At((usize, usize)),
    Type(&'t str),
}

/// The parts of the lists: those of nested extensions, and the content of any other node.
const NESTED_SLOTS: usize = 1;
const CONTENT: usize = 2;

/// What stands below an extension node, with its path.
struct Places<K, T, const PARTS: usize> {
    all: Vec<(String, T)>,
    /// The entries by their key, in the parts that are searched one after the other. The last part is
    /// for a fallback, which mostly holds the same nodes.
    at: [HashMap<K, Vec<usize>>; PARTS],
    /// The entries for one node of a longer list, which stand between the lists.
    singles: HashMap<K, Vec<usize>>,
    /// The entry after the last one found: a renderer mostly returns nodes in their order.
    next: usize,
    /// The entry behind the last one found and all in it, where the slots of the next extension stand.
    next_slot: usize,
    /// The last one found is one node of a longer list, and its path that of the node.
    is_single: bool,
}

impl<K: Eq + Hash, T, const PARTS: usize> Places<K, T, PARTS> {
    fn new() -> Self {
        Self {
            all: Vec::new(),
            at: std::array::from_fn(|_| HashMap::new()),
            singles: HashMap::new(),
            next: 0,
            next_slot: 0,
            is_single: false,
        }
    }

    fn push(&mut self, part: usize, key: K, path: String, value: T) {
        if let Some(at) = self.at.get_mut(part) {
            at.entry(key).or_default().push(self.all.len());
        }
        self.all.push((path, value));
    }

    fn push_single(&mut self, key: K, path: String, value: T) {
        self.singles.entry(key).or_default().push(self.all.len());
        self.all.push((path, value));
    }

    /// The first entry for one node behind all that was found, and before `end`.
    fn single(&self, key: &K, end: usize, same: impl Fn(&usize) -> bool) -> Option<usize> {
        let at = self.singles.get(key)?;
        let from = at.partition_point(|i| *i < self.next_slot);
        let near = at.iter().skip(from).copied();
        near.take_while(|i| *i < end).find(same)
    }

    /// The next whole list, with its part.
    fn whole(&self, key: &K, same: impl Fn(&usize) -> bool) -> Option<(usize, usize)> {
        self.at.iter().enumerate().find_map(|(part, at)| {
            let at = at.get(key)?;
            let next = if part == NESTED_SLOTS {
                self.next_slot
            } else {
                self.next
            };
            let (before, after) = at.split_at(at.partition_point(|i| *i < next));
            let found = after.iter().chain(before).copied().find(&same)?;
            Some((part, found))
        })
    }

    fn find(&mut self, key: &K, same: impl Fn(&T) -> bool) -> Option<&str> {
        let (all, next) = (&self.all, self.next);
        let same = |i: &usize| all.get(*i).is_some_and(|(_, value)| same(value));
        let whole = self.whole(key, same);
        let single = match whole {
            Some((part, _)) if part < CONTENT => None,
            Some((_, found)) if found >= next => self.single(key, found, same),
            _ => self.single(key, all.len(), same),
        };
        let (part, mut found) = single.map(|at| (CONTENT, at)).or(whole)?;
        // Equal content on the way to a nested slot is returned first, unless it stands deeper: titles come before bodies.
        if part == NESTED_SLOTS
            && let Some(at) = self.at.get(CONTENT).and_then(|at| at.get(key))
        {
            let depth = |i: usize| all.get(i).map_or(0, |(path, _)| path.matches('/').count());
            let from = at.partition_point(|i| *i < next);
            let mut near = at
                .iter()
                .skip(from)
                .copied()
                .take_while(|i| found < self.next_slot || *i < found);
            found = near
                .find(|i| same(i) && depth(*i) <= depth(found))
                .unwrap_or(found);
        }
        let (path, _) = all.get(found)?;
        let is_below = |(below, _): &&(String, T)| {
            let below = below.strip_prefix(path.as_str());
            below.is_some_and(|rest| rest.starts_with('/'))
        };
        self.next = found + 1;
        self.next_slot = self.next + all.iter().skip(self.next).take_while(is_below).count();
        self.is_single = single.is_some();
        if self.is_single {
            self.next = self.next_slot;
        }
        Some(path)
    }
}

pub(crate) struct Returned<'t> {
    copy: &'t [Node<'t>],
    /// Made for the first content that is no whole list.
    nodes: Option<Places<Key<'t>, V<'t>, 2>>,
    /// The node lists, by length and first node. A renderer mostly returns a whole slot, so its own
    /// slots are the first part and those of nested extensions the second.
    lists: Places<(usize, Key<'t>), Arr<'t>, 4>,
}

/// The offsets of a node, or its type where it has none.
fn key(node: V<'_>) -> Key<'_> {
    match node.offsets() {
        Some(offsets) => Key::At(offsets),
        None => Key::Type(node.ty().as_str().unwrap_or_default()),
    }
}

fn identity(node: &Node<'_>) -> Option<Identity> {
    match node {
        Node::BlockExtension(ext) => Some(ext.identity.get()),
        Node::InlineExtension(ext) => Some(ext.identity.get()),
        _ => None,
    }
}

enum Below<'t> {
    List(Arr<'t>),
    /// A node, and the list of it alone where it stands beside others.
    Node(V<'t>, Option<Arr<'t>>),
}

/// A node list on the way of [`each_below`].
struct Slot<'t> {
    nodes: Arr<'t>,
    step: String,
    /// The length of the path of the node that holds the list.
    at: usize,
    part: usize,
    fallback: bool,
    single: bool,
    /// The next node in the list.
    next: usize,
}

/// The lists of a node with the path `path`, the last one first.
fn slots_of<'t>(node: V<'t>, path: &str, fallback: bool) -> Vec<Slot<'t>> {
    let mut slots = Vec::new();
    for_each_slot(node, false, &mut |nodes, step, single| {
        let fallback = fallback || step == "fallback";
        let part = match (path.is_empty(), step.starts_with("slots/")) {
            _ if fallback => 3,
            (true, _) => 0,
            (_, true) => 1,
            _ => 2,
        };
        slots.push(Slot {
            nodes,
            step: step.to_string(),
            at: path.len(),
            part,
            fallback,
            single,
            next: 0,
        });
    });
    slots.reverse();
    slots
}

/// Calls `visit` for each node list below `node` and each node in it, with its part and its path. The open lists wait
/// in a `Vec`: a chain of includes nests past the depth of one file.
fn each_below<'t>(node: V<'t>, visit: &mut dyn FnMut(usize, &str, Below<'t>)) {
    let mut path = String::new();
    let mut open = slots_of(node, &path, false);
    while let Some(slot) = open.last_mut() {
        path.truncate(slot.at);
        path.push('/');
        path.push_str(&slot.step);
        let (nodes, i, part, fallback) = (slot.nodes, slot.next, slot.part, slot.fallback);
        slot.next += 1;
        if i == 0 {
            visit(part, &path, Below::List(nodes));
        }
        let Some(child) = nodes.get(i) else {
            open.pop();
            continue;
        };
        if !slot.single {
            path.push('/');
            path.push_str(&i.to_string());
        }
        let alone = (nodes.len() > 1).then(|| nodes.slice(i, i + 1)).flatten();
        visit(part, &path, Below::Node(child, alone));
        open.extend(slots_of(child, &path, fallback));
    }
}

impl<'t> Returned<'t> {
    /// `copy` holds the extension node alone.
    pub(crate) fn new(copy: &'t [Node<'t>]) -> Self {
        let mut lists = Places::new();
        for node in copy {
            each_below(V::Node(node), &mut |part, path, below| match below {
                Below::List(nodes) => {
                    if let Some(first) = nodes.iter().next() {
                        lists.push(part, (nodes.len(), key(first)), path.to_string(), nodes);
                    }
                }
                // A position already tells equal nodes apart.
                Below::Node(node, Some(alone)) if part <= CONTENT && node.offsets().is_none() => {
                    lists.push_single((1, key(node)), path.to_string(), alone);
                }
                Below::Node(..) => {}
            });
        }
        Self {
            copy,
            nodes: None,
            lists,
        }
    }

    fn nodes(copy: &'t [Node<'t>]) -> Places<Key<'t>, V<'t>, 2> {
        let mut found = Places::new();
        for node in copy {
            each_below(V::Node(node), &mut |part, path, below| {
                if let Below::Node(node, _) = below {
                    found.push(part / 3, key(node), path.to_string(), node);
                }
            });
        }
        found
    }

    /// The path of the node that `node` is an unchanged copy of, or with `placed` a copy at the
    /// same position.
    fn find(&mut self, node: V<'t>, placed: bool) -> Option<&str> {
        let key = key(node);
        let placed = placed && matches!(key, Key::At(_));
        let same = |found: &V<'_>| {
            found.ty().as_str() == node.ty().as_str()
                && (placed || (trees_equal(*found, node) && same_indices(*found, node)))
        };
        let nodes = self.nodes.get_or_insert_with(|| Self::nodes(self.copy));
        nodes.find(&key, same)
    }

    /// Whether `node` is the extension node itself, also where the renderer changed a clone of it.
    fn is_root(&self, node: V<'t>) -> bool {
        let (Some(root), V::Node(node)) = (self.copy.first(), node) else {
            return false;
        };
        identity(root).is_some_and(|id| Some(id) == identity(node))
    }

    fn is_unchanged_root(&self, node: V<'t>) -> bool {
        let root = self.copy.first().map(V::Node);
        self.is_root(node)
            && root.is_some_and(|root| trees_equal(root, node) && same_indices(root, node))
    }

    /// The path of the list that `nodes` is an unchanged copy of. Equal nodes without a position can
    /// stand in more than one list.
    fn find_list(&mut self, nodes: Arr<'t>) -> Option<&str> {
        let first = key(nodes.iter().next()?);
        let same = |found: &Arr<'_>| lists_equal(*found, nodes) && all_same_indices(*found, nodes);
        self.lists.find(&(nodes.len(), first), same)
    }

    /// The paths below the extension node of the `losses`, given as paths in the tree the core
    /// rendered `content` as, whose nodes are `nodes`.
    pub(crate) fn paths(
        &mut self,
        content: &Content,
        nodes: &'t [Node<'t>],
        losses: &HashMap<usize, String>,
    ) -> HashMap<usize, String> {
        let top = if content.block {
            "/children"
        } else {
            "/children/0/children"
        };
        let losses = losses.iter();
        let losses = losses.filter_map(|(site, path)| Some((*site, path.strip_prefix(top)?)));
        if let Some(list) = self.find_list(Arr::Nodes(nodes)).map(str::to_string) {
            let below = if self.lists.is_single { "/0" } else { "" };
            let losses = losses.filter_map(|(site, path)| Some((site, path.strip_prefix(below)?)));
            return losses
                .map(|(site, path)| (site, format!("{list}{path}")))
                .collect();
        }
        let mut losses: Vec<(usize, &str)> = losses.collect();
        losses.sort_unstable_by_key(|(_, path)| path.split('/').map(step).collect::<Vec<_>>());
        let mut known = HashMap::new();
        losses
            .into_iter()
            .filter_map(|(site, path)| Some((site, self.path(V::Nodes(nodes), path, &mut known)?)))
            .collect()
    }

    /// The path of the outermost unchanged node that holds the loss, and the rest of the loss's own.
    fn path<'p>(
        &mut self,
        content: V<'t>,
        loss: &'p str,
        known: &mut HashMap<&'p str, Option<String>>,
    ) -> Option<String> {
        let ends = loss.match_indices('/').map(|(at, _)| at).skip(1);
        for end in ends.chain([loss.len()]) {
            let (outer, rest) = loss.split_at(end);
            let Some(node) = content.lookup(outer).filter(|v| v.ty().as_str().is_some()) else {
                continue;
            };
            let place = known.entry(outer).or_insert_with(|| {
                if self.is_unchanged_root(node) {
                    return Some(String::new());
                }
                self.find(node, false).map(str::to_string)
            });
            if let Some(place) = place {
                return Some(format!("{place}{rest}"));
            }
            if rest.is_empty() {
                if self.is_root(node) {
                    return Some(String::new());
                }
                return self.find(node, true).map(str::to_string);
            }
        }
        None
    }
}

/// Whether a path below one of two equal nodes names the same node below the other: equal trees can
/// split their text into different nodes.
fn same_indices(a: V<'_>, b: V<'_>) -> bool {
    lists_of(a, b).is_some_and(same_indices_in)
}

fn all_same_indices(a: Arr<'_>, b: Arr<'_>) -> bool {
    same_indices_in(vec![(a, b)])
}

fn same_indices_in(mut open: Vec<(Arr<'_>, Arr<'_>)>) -> bool {
    while let Some((a, b)) = open.pop() {
        if a.len() != b.len() {
            return false;
        }
        for (a, b) in a.into_iter().zip(b) {
            let Some(lists) = lists_of(a, b).filter(|_| a.ty().as_str() == b.ty().as_str()) else {
                return false;
            };
            open.extend(lists);
        }
    }
    true
}

/// The lists of two nodes in pairs, if they hold the same number.
fn lists_of<'a, 'b>(a: V<'a>, b: V<'b>) -> Option<Vec<(Arr<'a>, Arr<'b>)>> {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for_each_slot(a, false, &mut |nodes, _, _| left.push(nodes));
    for_each_slot(b, false, &mut |nodes, _, _| right.push(nodes));
    (left.len() == right.len()).then(|| left.into_iter().zip(right).collect())
}

/// A path step in tree order: an index by its number.
fn step(name: &str) -> (usize, &str) {
    (name.parse().unwrap_or(0), name)
}
