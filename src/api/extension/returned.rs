//! Where the content a renderer returned stands in its extension node, for the
//! paths of the losses the core reported in it (C2-H-205, C2-A-173).

use super::Content;
use crate::ast::Node;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, lists_equal, trees_equal};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(PartialEq, Eq, Hash)]
enum Key<'t> {
    At((usize, usize)),
    Type(&'t str),
}

/// How many places are compared with a content without losses, so that many changed ones cost no quadratic work.
const MOST_PASSED: usize = 64;

/// What stands below an extension node, with its path.
struct Places<K, T> {
    all: Vec<(String, T)>,
    /// The entries by their key at each depth, the outermost first: a renderer returns what holds a node before the
    /// node. A fallback mostly holds the same nodes, so it is searched last.
    at: [Vec<HashMap<K, Vec<usize>>>; 2],
    /// The entry behind the last one found and all below it: a renderer mostly returns nodes in their order.
    next: usize,
}

impl<K: Eq + Hash, T> Places<K, T> {
    fn new() -> Self {
        Self {
            all: Vec::new(),
            at: [Vec::new(), Vec::new()],
            next: 0,
        }
    }

    fn push(&mut self, at: Depth, key: K, path: String, value: T) {
        let [slots, fallback] = &mut self.at;
        let part = if at.fallback { fallback } else { slots };
        if part.len() <= at.depth {
            part.resize_with(at.depth + 1, HashMap::new);
        }
        if let Some(part) = part.get_mut(at.depth) {
            part.entry(key).or_default().push(self.all.len());
        }
        self.all.push((path, value));
    }

    /// The path of the first `same` entry among `most` of the key at each depth, those behind the last one found first.
    fn find(&mut self, key: &K, most: usize, same: impl Fn(&T) -> bool) -> Option<&str> {
        let (all, next) = (&self.all, self.next);
        let found = self.at.iter().flatten().find_map(|at| {
            let at = at.get(key)?;
            let (before, after) = at.split_at(at.partition_point(|i| *i < next));
            let mut near = after.iter().chain(before).copied().take(most);
            near.find(|i| all.get(*i).is_some_and(|(_, value)| same(value)))
        })?;
        let (path, _) = all.get(found)?;
        let is_below = |(below, _): &&(String, T)| {
            below
                .strip_prefix(path.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        };
        let below = all.iter().skip(found + 1).take_while(is_below).count();
        self.next = found + 1 + below;
        Some(path)
    }
}

pub(crate) struct Returned<'t> {
    copy: &'t [Node<'t>],
    /// Made for the first content that is no whole list.
    nodes: Option<Places<Key<'t>, V<'t>>>,
    /// The node lists, by length and first node.
    lists: Places<(usize, Key<'t>), Arr<'t>>,
}

/// The offsets of a node, or its type where it has none.
fn key(node: V<'_>) -> Key<'_> {
    match node.offsets() {
        Some(offsets) => Key::At(offsets),
        None => Key::Type(node.ty().as_str().unwrap_or_default()),
    }
}

enum Below<'t> {
    List(Arr<'t>),
    Node(V<'t>),
}

/// How far below the extension node a slot stands.
#[derive(Clone, Copy, Default)]
struct Depth {
    depth: usize,
    fallback: bool,
}

/// Calls `visit` for each node list below `node`, which stands at `depth`, and each node in it, with its path.
fn each_below<'t>(
    node: V<'t>,
    path: &mut String,
    at: Depth,
    visit: &mut dyn FnMut(Depth, &str, Below<'t>),
) {
    for_each_slot(node, false, &mut |nodes, step, single| {
        let at = Depth {
            depth: at.depth,
            fallback: at.fallback || step == "fallback",
        };
        let slot = path.len();
        path.push('/');
        path.push_str(step);
        visit(at, path, Below::List(nodes));
        for (i, child) in nodes.into_iter().enumerate() {
            let list = path.len();
            if !single {
                path.push('/');
                path.push_str(&i.to_string());
            }
            visit(at, path, Below::Node(child));
            let below = Depth {
                depth: at.depth + 1,
                ..at
            };
            each_below(child, path, below, visit);
            path.truncate(list);
        }
        path.truncate(slot);
    });
}

impl<'t> Returned<'t> {
    /// `copy` holds the extension node alone.
    pub(crate) fn new(copy: &'t [Node<'t>]) -> Self {
        let mut lists = Places::new();
        for node in copy {
            each_below(
                V::Node(node),
                &mut String::new(),
                Depth::default(),
                &mut |at, path, below| {
                    if let Below::List(nodes) = below
                        && let Some(first) = nodes.iter().next()
                    {
                        lists.push(at, (nodes.len(), key(first)), path.to_string(), nodes);
                    }
                },
            );
        }
        Self {
            copy,
            nodes: None,
            lists,
        }
    }

    fn nodes(copy: &'t [Node<'t>]) -> Places<Key<'t>, V<'t>> {
        let mut found = Places::new();
        for node in copy {
            each_below(
                V::Node(node),
                &mut String::new(),
                Depth::default(),
                &mut |at, path, below| {
                    if let Below::Node(node) = below {
                        found.push(at, key(node), path.to_string(), node);
                    }
                },
            );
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
        nodes.find(&key, usize::MAX, same)
    }

    /// The path of the list that `nodes` is an unchanged copy of. Equal nodes without a position can
    /// stand in more than one list.
    fn find_list(&mut self, nodes: Arr<'t>, most: usize) -> Option<&str> {
        let first = key(nodes.iter().next()?);
        let same = |found: &Arr<'_>| lists_equal(*found, nodes) && all_same_indices(*found, nodes);
        self.lists.find(&(nodes.len(), first), most, same)
    }

    /// Passes a content without losses, so that an equal one behind it is found at its own place.
    pub(crate) fn pass(&mut self, nodes: &'t [Node<'t>]) {
        let nodes = Arr::Nodes(nodes);
        // Offsets tell equal content apart.
        if nodes
            .iter()
            .next()
            .is_some_and(|node| node.offsets().is_none())
        {
            self.find_list(nodes, MOST_PASSED);
        }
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
        if let Some(list) = self.find_list(Arr::Nodes(nodes), usize::MAX) {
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
            let place = known
                .entry(outer)
                .or_insert_with(|| self.find(node, false).map(str::to_string));
            if let Some(place) = place {
                return Some(format!("{place}{rest}"));
            }
            if rest.is_empty() {
                return self.find(node, true).map(str::to_string);
            }
        }
        None
    }
}

/// Whether a path below one of two equal nodes names the same node below the other: equal trees can
/// split their text into different nodes.
fn same_indices(a: V<'_>, b: V<'_>) -> bool {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for_each_slot(a, false, &mut |nodes, _, _| left.push(nodes));
    for_each_slot(b, false, &mut |nodes, _, _| right.push(nodes));
    left.len() == right.len()
        && left
            .into_iter()
            .zip(right)
            .all(|(a, b)| all_same_indices(a, b))
}

fn all_same_indices(a: Arr<'_>, b: Arr<'_>) -> bool {
    let same = |(a, b): (V<'_>, V<'_>)| a.ty().as_str() == b.ty().as_str() && same_indices(a, b);
    a.len() == b.len() && a.into_iter().zip(b).all(same)
}

/// A path step in tree order: an index by its number.
fn step(name: &str) -> (usize, &str) {
    (name.parse().unwrap_or(0), name)
}
