//! Where the content a renderer returned stands in its extension node, for the
//! paths of the losses the core reported in it (C2-H-205, C2-A-173).

use super::Content;
use crate::ast::Node;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, lists_equal, trees_equal};
use std::collections::HashMap;
use std::hash::Hash;

type Key<'t> = (&'t str, Option<(usize, usize)>);

/// What stands below an extension node, with its path.
struct Places<K, T, const PARTS: usize> {
    all: Vec<(String, T)>,
    /// The entries by their key, in the parts that are searched one after the other. The last part is
    /// for a fallback, which mostly holds the same nodes.
    at: [HashMap<K, Vec<usize>>; PARTS],
    /// The entry after the last one found: a renderer mostly returns nodes in their order.
    next: usize,
}

impl<K: Eq + Hash, T, const PARTS: usize> Places<K, T, PARTS> {
    fn new() -> Self {
        Self {
            all: Vec::new(),
            at: std::array::from_fn(|_| HashMap::new()),
            next: 0,
        }
    }

    fn push(&mut self, part: usize, key: K, path: String, value: T) {
        if let Some(at) = self.at.get_mut(part) {
            at.entry(key).or_default().push(self.all.len());
        }
        self.all.push((path, value));
    }

    fn find(&mut self, key: &K, same: impl Fn(&T) -> bool) -> Option<&str> {
        let (all, next) = (&self.all, self.next);
        let found = self.at.iter().find_map(|at| {
            let at = at.get(key)?;
            let (before, after) = at.split_at(at.partition_point(|i| *i < next));
            let mut near = after.iter().chain(before).copied();
            near.find(|i| all.get(*i).is_some_and(|(_, value)| same(value)))
        })?;
        self.next = found + 1;
        all.get(found).map(|(path, _)| path.as_str())
    }
}

pub(crate) struct Returned<'t> {
    nodes: Places<Key<'t>, V<'t>, 2>,
    /// The node lists, by length and first node. A renderer mostly returns a whole slot, so its own
    /// slots are the first part and those of nested extensions the second.
    lists: Places<(usize, Key<'t>), Arr<'t>, 4>,
}

fn key(node: V<'_>) -> Key<'_> {
    (node.ty().as_str().unwrap_or_default(), node.offsets())
}

impl<'t> Returned<'t> {
    /// `copy` holds the extension node alone.
    pub(crate) fn new(copy: &'t [Node<'t>]) -> Self {
        let mut found = Self {
            nodes: Places::new(),
            lists: Places::new(),
        };
        for node in copy {
            found.below(V::Node(node), "", 0);
        }
        found
    }

    fn below(&mut self, node: V<'t>, path: &str, part: usize) {
        for_each_slot(node, false, &mut |nodes, step, single| {
            let part = part.max(usize::from(step == "fallback"));
            if let Some(first) = nodes.iter().next() {
                let key = (nodes.len(), key(first));
                let part = match part {
                    0 if path.is_empty() => 0,
                    0 if step.starts_with("slots/") => 1,
                    0 => 2,
                    _ => 3,
                };
                self.lists.push(part, key, format!("{path}/{step}"), nodes);
            }
            for (i, child) in nodes.into_iter().enumerate() {
                let path = if single {
                    format!("{path}/{step}")
                } else {
                    format!("{path}/{step}/{i}")
                };
                self.nodes.push(part, key(child), path.clone(), child);
                self.below(child, &path, part);
            }
        });
    }

    /// The path of the node that `node` is an unchanged copy of, or with `placed` a copy at the
    /// same position.
    fn find(&mut self, node: V<'t>, placed: bool) -> Option<&str> {
        let key = key(node);
        let placed = placed && key.1.is_some();
        let same =
            |found: &V<'_>| placed || (trees_equal(*found, node) && same_indices(*found, node));
        self.nodes.find(&key, same)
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
        if let Some(list) = self.find_list(Arr::Nodes(nodes)) {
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
