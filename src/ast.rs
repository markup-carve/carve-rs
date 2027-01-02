//! The typed AST 2.0 (`ast.md`). The node structs and the `Node` enum are
//! generated from `spec-data/ast-schema.json` by `build.rs` in two families:
//! the arena tree here, which borrows its strings and nodes from an
//! [`Arena`](crate::Arena) and the source, and the owned tree in [`owned`].
//! This module adds the value types the schema defines inline.

use serde::Serialize;

pub(crate) mod deep;
pub(crate) mod extension;
pub(crate) mod identity;
pub(crate) mod preorder;
pub use extension::{ExtensionForm, ExtensionPayload, ExtensionSlot, ExtensionSource};

/// A source range of the arena tree (C2-A-140). The fields are `u32`, which
/// halves the size of every position; a value past `u32::MAX` saturates (see
/// [`Pos::at`]). The owned [`owned::Pos`] carries `file` as a string.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Pos {
    /// `startLine`.
    pub start_line: u32,
    /// `endLine`.
    pub end_line: u32,
    /// `startColumn`.
    pub start_column: u32,
    /// `endColumn`.
    pub end_column: u32,
    /// `startOffset`.
    pub start_offset: u32,
    /// `endOffset`.
    pub end_offset: u32,
    /// `file` of a node copied in from an owned tree (C2-A-142); only the
    /// arena that made it reads it back.
    #[serde(skip)]
    pub file: Option<FileRef>,
}

/// The file of an arena [`Pos`]: a handle into the arena it was copied into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FileRef(std::num::NonZeroU32);

impl FileRef {
    pub(crate) fn at(index: usize) -> Self {
        let n = u32::try_from(index).map_or(u32::MAX, |n| n.saturating_add(1));
        Self(std::num::NonZeroU32::new(n).unwrap_or(std::num::NonZeroU32::MAX))
    }

    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0.get() - 1).unwrap_or(usize::MAX)
    }
}

impl Pos {
    /// A field value from a count, saturated at `u32::MAX`.
    #[must_use]
    pub fn at(n: usize) -> u32 {
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The start offset as an index.
    #[must_use]
    pub fn start(&self) -> usize {
        usize::try_from(self.start_offset).unwrap_or(usize::MAX)
    }

    /// The end offset as an index.
    #[must_use]
    pub fn end(&self) -> usize {
        usize::try_from(self.end_offset).unwrap_or(usize::MAX)
    }

    /// The range as an owned value, without a file.
    #[must_use]
    pub fn owned(&self) -> owned::Pos {
        owned::Pos {
            start_line: self.start_line,
            end_line: self.end_line,
            start_column: self.start_column,
            end_column: self.end_column,
            start_offset: self.start_offset,
            end_offset: self.end_offset,
            file: None,
        }
    }

    /// The owned value with the file `arena` keeps for it.
    pub(crate) fn owned_in(&self, arena: Option<&crate::Arena>) -> owned::Pos {
        let mut out = self.owned();
        out.file = self.file.zip(arena).and_then(|(r, a)| a.file_of(r));
        out
    }
}

fn empty<T>(s: &&[T]) -> bool {
    s.is_empty()
}

/// `attrs` of a node (C2-A-032): id, classes and the ordered key pairs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Attrs<'a> {
    /// The id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<&'a str>,
    /// The classes in order.
    #[serde(skip_serializing_if = "empty")]
    pub classes: &'a [&'a str],
    /// The key-value pairs in order.
    #[serde(rename = "keyValues", skip_serializing_if = "empty")]
    pub key_values: &'a [(&'a str, &'a str)],
}

impl<'a> Attrs<'a> {
    /// True when the block holds no part.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.id.is_none() && self.classes.is_empty() && self.key_values.is_empty()
    }

    /// The value of a key, compared without ASCII case (C2-A-035).
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.key_values
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| *v)
    }

    /// The attributes as an owned value.
    #[must_use]
    pub fn owned(&self) -> owned::Attrs {
        owned::Attrs {
            id: self.id.map(str::to_string),
            classes: self.classes.iter().map(|c| (*c).to_string()).collect(),
            key_values: self
                .key_values
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }
}

/// `list.marker` (C2-A-054, C2-A-056).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Marker<'a> {
    /// `kind`.
    pub kind: &'a str,
    /// `char`.
    #[serde(rename = "char", skip_serializing_if = "Option::is_none")]
    pub bullet: Option<&'a str>,
    /// `style`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<&'a str>,
    /// `delimiter`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<&'a str>,
    /// `start`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
}

impl Marker<'_> {
    /// The marker as an owned value.
    #[must_use]
    pub fn owned(&self) -> owned::Marker {
        owned::Marker {
            kind: self.kind.to_string(),
            bullet: self.bullet.map(str::to_string),
            style: self.style.map(str::to_string),
            delimiter: self.delimiter.map(str::to_string),
            start: self.start,
        }
    }
}

/// `list_item.task` (C2-A-060).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Task<'a> {
    /// `mark`.
    pub mark: &'a str,
}

impl Task<'_> {
    /// The task as an owned value.
    #[must_use]
    pub fn owned(&self) -> owned::Task {
        owned::Task {
            mark: self.mark.to_string(),
        }
    }
}

/// Child nodes as owned values, converted last to first: the arena reads and
/// the later drop of the owned tree then start at the most recently written
/// memory, which matters once a tree outgrows the cache (carve-rs#4824).
pub(crate) fn owned_nodes(nodes: &[Node<'_>], t: &crate::owned_str::Texts<'_>) -> owned::Children {
    if let Some(done) = t.converted(nodes) {
        return done;
    }
    match nodes {
        [] => owned::Children::new(),
        [one] => std::iter::once(one.owned_with(t)).collect(),
        _ => {
            let mut out: owned::Children = nodes.iter().rev().map(|n| n.owned_with(t)).collect();
            out.reverse();
            out
        }
    }
}

/// The owned tree: the same types with owned strings, boxed nodes and child
/// lists, for trees that are kept, cloned or deserialized.
pub mod owned {
    use std::ops::{Deref, DerefMut, RangeBounds};

    mod fields;
    pub use fields::{
        BibliographyMetadata, CitationLocator, Dir, HeaderFooter, IncludeCode, IncludeColumns,
        IncludeAuto, IncludeOptions, IncludeShift, Metadata, MetadataValue, NestedNodes,
        Placement, Resource, Stage,
    };

    pub use crate::owned_str::Str;

    pub use super::extension::owned::{
        ExtensionPayload, ExtensionSlot, ExtensionSlots, ExtensionSource,
    };

    // The engine's tests read and write owned trees through it too.
    #[cfg(carve_internal)]
    #[doc(hidden)]
    pub mod wire;
    #[cfg(not(carve_internal))]
    pub(crate) mod wire;
    pub(crate) use wire::{node_from_value, node_to_value, nodes_from,
        arena_to_value, owned_to_value,
        Ser, Wire, WireSer, document_from_value, from_value, to_value, typed_from, typed_to_arena_json,
        with_typed_json_mut,
    };

    /// A source range (C2-A-140) with the file an included node came from
    /// (C2-A-142, C2-N-019).
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct Pos {
        /// `startLine`.
        pub start_line: u32,
        /// `endLine`.
        pub end_line: u32,
        /// `startColumn`.
        pub start_column: u32,
        /// `endColumn`.
        pub end_column: u32,
        /// `startOffset`.
        pub start_offset: u32,
        /// `endOffset`.
        pub end_offset: u32,
        /// `file`: the included file the node was read from, absent for the
        /// top-level source.
        pub file: Option<Str>,
    }

    impl Pos {
        /// The start offset as an index.
        #[must_use]
        pub fn start(&self) -> usize {
            usize::try_from(self.start_offset).unwrap_or(usize::MAX)
        }

        /// The end offset as an index.
        #[must_use]
        pub fn end(&self) -> usize {
            usize::try_from(self.end_offset).unwrap_or(usize::MAX)
        }

        /// The range without its file.
        #[must_use]
        pub(crate) fn range(&self) -> super::Pos {
            super::Pos {
                start_line: self.start_line,
                end_line: self.end_line,
                start_column: self.start_column,
                end_column: self.end_column,
                start_offset: self.start_offset,
                end_offset: self.end_offset,
                file: None,
            }
        }

        /// The position in the arena `a`, which keeps its file.
        #[must_use]
        pub(crate) fn in_arena(&self, a: &crate::Arena) -> super::Pos {
            super::Pos {
                file: self.file.as_ref().map(|f| a.file(f)),
                ..self.range()
            }
        }
    }

    /// An owned list of AST child nodes.
    ///
    /// It behaves like a mutable slice and can be converted to or from a `Vec<Node>`. Its storage layout is private.
    ///
    /// ```
    /// use carve::api::ast::{Children, Node, Text};
    /// let mut children = Children::new();
    /// children.push(Node::Text(Box::new(Text::default())));
    /// assert_eq!(children.len(), 1);
    /// let nodes: Vec<Node> = children.into();
    /// assert_eq!(nodes.len(), 1);
    /// ```
    #[derive(Debug, Default, PartialEq)]
    pub struct Children(smallvec::SmallVec<[Node; 1]>);

    impl Clone for Children {
        // Runs once per level: an iterator chain here takes half as much stack again in a debug build.
        fn clone(&self) -> Self {
            if let Some(copy) = super::deep::copied_part(self) {
                return copy;
            }
            let mut copy = Self::with_capacity(self.len());
            for node in self.as_slice() {
                copy.push(node.clone());
            }
            copy
        }
    }

    impl Children {
        /// Creates an empty child list.
        #[must_use]
        pub fn new() -> Self {
            Self::default()
        }

        /// Creates an empty child list with space for at least `capacity` nodes.
        #[must_use]
        pub fn with_capacity(capacity: usize) -> Self {
            Self(smallvec::SmallVec::with_capacity(capacity))
        }

        /// Returns the child nodes as a slice.
        #[must_use]
        pub fn as_slice(&self) -> &[Node] {
            &self.0
        }

        /// Returns the child nodes as a mutable slice.
        pub fn as_mut_slice(&mut self) -> &mut [Node] {
            &mut self.0
        }

        /// Returns the number of nodes that fit without growing storage.
        #[must_use]
        pub fn capacity(&self) -> usize {
            self.0.capacity()
        }

        /// Reserves space for at least `additional` more nodes.
        pub fn reserve(&mut self, additional: usize) {
            self.0.reserve(additional);
        }

        /// Appends a node.
        pub fn push(&mut self, node: Node) {
            self.0.push(node);
        }

        /// Removes and returns the last node, if any.
        pub fn pop(&mut self) -> Option<Node> {
            self.0.pop()
        }

        /// Inserts a node before `index`.
        pub fn insert(&mut self, index: usize, node: Node) {
            self.0.insert(index, node);
        }

        /// Removes and returns the node at `index`.
        pub fn remove(&mut self, index: usize) -> Node {
            self.0.remove(index)
        }

        /// Removes a node by swapping the last node into its position.
        pub fn swap_remove(&mut self, index: usize) -> Node {
            self.0.swap_remove(index)
        }

        /// Moves all nodes from `other` to the end of this list.
        pub fn append(&mut self, other: &mut Self) {
            self.0.extend(other.0.drain(..));
        }

        /// Keeps the first `len` nodes.
        pub fn truncate(&mut self, len: usize) {
            self.0.truncate(len);
        }

        /// Removes every node.
        pub fn clear(&mut self) {
            self.0.clear();
        }

        /// Removes a range and yields its nodes in order.
        pub fn drain<R: RangeBounds<usize>>(
            &mut self,
            range: R,
        ) -> impl DoubleEndedIterator<Item = Node> + ExactSizeIterator + '_ {
            self.0.drain(range)
        }

        /// Keeps only nodes for which `keep` returns true.
        pub fn retain(&mut self, mut keep: impl FnMut(&Node) -> bool) {
            self.0.retain(|node| keep(node));
        }
    }

    impl Deref for Children {
        type Target = [Node];

        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl DerefMut for Children {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.0
        }
    }

    impl AsRef<[Node]> for Children {
        fn as_ref(&self) -> &[Node] {
            self
        }
    }

    impl AsMut<[Node]> for Children {
        fn as_mut(&mut self) -> &mut [Node] {
            self
        }
    }

    impl PartialEq<Vec<Node>> for Children {
        fn eq(&self, other: &Vec<Node>) -> bool {
            self.as_slice() == other.as_slice()
        }
    }

    impl PartialEq<Children> for Vec<Node> {
        fn eq(&self, other: &Children) -> bool {
            self.as_slice() == other.as_slice()
        }
    }

    impl From<Vec<Node>> for Children {
        fn from(nodes: Vec<Node>) -> Self {
            Self(smallvec::SmallVec::from_vec(nodes))
        }
    }

    impl From<Children> for Vec<Node> {
        fn from(nodes: Children) -> Self {
            nodes.0.into_vec()
        }
    }

    impl FromIterator<Node> for Children {
        fn from_iter<T: IntoIterator<Item = Node>>(iter: T) -> Self {
            Self(iter.into_iter().collect())
        }
    }

    impl Extend<Node> for Children {
        fn extend<T: IntoIterator<Item = Node>>(&mut self, iter: T) {
            self.0.extend(iter);
        }
    }

    /// An iterator that owns the nodes removed from [`Children`].
    pub struct ChildrenIntoIter(smallvec::IntoIter<[Node; 1]>);

    impl Iterator for ChildrenIntoIter {
        type Item = Node;

        fn next(&mut self) -> Option<Node> {
            self.0.next()
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            self.0.size_hint()
        }
    }

    impl DoubleEndedIterator for ChildrenIntoIter {
        fn next_back(&mut self) -> Option<Node> {
            self.0.next_back()
        }
    }

    impl ExactSizeIterator for ChildrenIntoIter {}

    impl IntoIterator for Children {
        type Item = Node;
        type IntoIter = ChildrenIntoIter;

        fn into_iter(self) -> Self::IntoIter {
            ChildrenIntoIter(self.0.into_iter())
        }
    }

    impl<'a> IntoIterator for &'a Children {
        type Item = &'a Node;
        type IntoIter = std::slice::Iter<'a, Node>;

        fn into_iter(self) -> Self::IntoIter {
            self.iter()
        }
    }

    impl<'a> IntoIterator for &'a mut Children {
        type Item = &'a mut Node;
        type IntoIter = std::slice::IterMut<'a, Node>;

        fn into_iter(self) -> Self::IntoIter {
            self.iter_mut()
        }
    }

    /// `attrs` of a node (C2-A-032): id, classes and the ordered key pairs.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct Attrs {
        /// The id.
        pub id: Option<String>,
        /// The classes in order.
        pub classes: Vec<String>,
        /// The key-value pairs in order.
        pub key_values: Vec<(String, String)>,
    }

    impl Attrs {
        /// True when the block holds no part.
        #[must_use]
        pub fn is_empty(&self) -> bool {
            self.id.is_none() && self.classes.is_empty() && self.key_values.is_empty()
        }

        /// The value of a key, compared without ASCII case (C2-A-035).
        #[must_use]
        pub fn get(&self, key: &str) -> Option<&str> {
            self.key_values
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.as_str())
        }

        /// Merges `later` into `self` (C2-A-035, C2-I-039): classes add up, a later
        /// id wins, a later key replaces the value at the first key's place.
        pub fn merge(&mut self, later: Attrs) {
            self.append(later);
            self.fold_keys();
        }

        /// [`Attrs::merge`] without the fold: a run of blocks appends each one and calls
        /// [`Attrs::fold_keys`] once, since a fold per block is quadratic in the keys.
        pub(crate) fn append(&mut self, later: Attrs) {
            if later.id.is_some() {
                self.id = later.id;
            }
            self.classes.extend(later.classes);
            self.key_values.extend(later.key_values);
        }

        /// Folds the keys of the appended blocks (C2-A-035).
        pub(crate) fn fold_keys(&mut self) {
            merge_keys_ordered(&mut self.key_values);
        }
    }

    /// Like [`dedupe_keys_semantic`], but a semantic key written after its other
    /// spelling is kept again at the end, so a later fold for a non-span node
    /// still sees the last value written (C2-A-035). Spans fold with
    /// [`dedupe_keys_semantic`], everything else with [`dedupe_keys`].
    pub(crate) fn merge_keys_ordered(kv: &mut Vec<(String, String)>) {
        let collides = kv.iter().any(|(k, _)| {
            ["abbr", "time", "kbd"]
                .iter()
                .any(|s| k.eq_ignore_ascii_case(s))
                && k.bytes().any(|b| b.is_ascii_uppercase())
        }) && kv
            .iter()
            .any(|(k, _)| ["abbr", "time", "kbd"].contains(&k.as_str()));
        if !collides {
            dedupe_keys_semantic(kv);
            return;
        }
        let mut out: Vec<(String, String)> = Vec::with_capacity(kv.len());
        // The last place of each spelling class; a semantic key's other class is `~`-marked.
        let mut last: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (key, value) in kv.drain(..) {
            let folded = key.to_ascii_lowercase();
            let semantic = ["abbr", "time", "kbd"].contains(&folded.as_str());
            let marked = format!("{folded}~");
            let (class, other) = match (semantic, key == folded) {
                (false, _) => (folded, None),
                (true, true) => (folded, Some(marked)),
                (true, false) => (marked, Some(folded)),
            };
            let at = last.get(&class).copied();
            let other_at = other.and_then(|o| last.get(&o).copied());
            if let Some(slot) = at
                .filter(|&i| other_at.is_none_or(|o| o < i))
                .and_then(|i| out.get_mut(i))
            {
                slot.1 = value;
            } else {
                last.insert(class, out.len());
                out.push((key, value));
            }
        }
        *kv = out;
    }

    /// A lower-case semantic span key is distinct from its ordinary upper-case spelling (C2-H-013).
    pub(crate) fn dedupe_keys_semantic(kv: &mut Vec<(String, String)>) {
        let mut out: Vec<(String, String)> = Vec::with_capacity(kv.len());
        if kv.len() <= 16 {
            for (key, value) in kv.drain(..) {
                let folded = key.to_ascii_lowercase();
                let semantic = ["abbr", "time", "kbd"].contains(&folded.as_str());
                let exact = key == folded;
                let slot = out.iter_mut().find(|(old, _)| {
                    old.eq_ignore_ascii_case(&key)
                        && (!semantic || (old == &old.to_ascii_lowercase()) == exact)
                });
                match slot {
                    Some((_, old_value)) => *old_value = value,
                    None => out.push((key, value)),
                }
            }
        } else {
            let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (key, value) in kv.drain(..) {
                let mut folded = key.to_ascii_lowercase();
                if ["abbr", "time", "kbd"].contains(&folded.as_str()) && key != folded {
                    folded.push('~');
                }
                if let Some(slot) = at.get(&folded).and_then(|&i| out.get_mut(i)) {
                    slot.1 = value;
                } else {
                    at.insert(folded, out.len());
                    out.push((key, value));
                }
            }
        }
        *kv = out;
    }

    /// Merges keys that are equal without ASCII case: the later value at the
    /// first key's place (C2-A-035). Linear: a long list goes through a map.
    pub(crate) fn dedupe_keys(kv: &mut Vec<(String, String)>) {
        let mut out: Vec<(String, String)> = Vec::with_capacity(kv.len());
        if kv.len() <= 16 {
            for (k, v) in kv.drain(..) {
                match out.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(&k)) {
                    Some(slot) => slot.1 = v,
                    None => out.push((k, v)),
                }
            }
        } else {
            let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for (k, v) in kv.drain(..) {
                if let Some(slot) = at
                    .get(&k.to_ascii_lowercase())
                    .and_then(|&i| out.get_mut(i))
                {
                    slot.1 = v;
                } else {
                    at.insert(k.to_ascii_lowercase(), out.len());
                    out.push((k, v));
                }
            }
        }
        *kv = out;
    }

    /// `list.marker` (C2-A-054, C2-A-056).
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct Marker {
        /// `kind`.
        pub kind: String,
        /// `char`.
        pub bullet: Option<String>,
        /// `style`.
        pub style: Option<String>,
        /// `delimiter`.
        pub delimiter: Option<String>,
        /// `start`.
        pub start: Option<i64>,
    }

    /// `list_item.task` (C2-A-060).
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct Task {
        /// `mark`.
        pub mark: String,
    }

    impl Attrs {
        /// The attributes copied into an arena.
        #[must_use]
        pub(crate) fn in_arena<'a>(&self, a: &'a crate::Arena) -> super::Attrs<'a> {
            super::Attrs {
                id: self.id.as_deref().map(|s| a.str(s)),
                classes: a.strs(&self.classes),
                key_values: a.pairs(&self.key_values),
            }
        }
    }

    impl Marker {
        /// The marker copied into an arena.
        #[must_use]
        pub(crate) fn in_arena<'a>(&self, a: &'a crate::Arena) -> super::Marker<'a> {
            super::Marker {
                kind: a.str(&self.kind),
                bullet: self.bullet.as_deref().map(|s| a.str(s)),
                style: self.style.as_deref().map(|s| a.str(s)),
                delimiter: self.delimiter.as_deref().map(|s| a.str(s)),
                start: self.start,
            }
        }
    }

    impl Task {
        /// The task copied into an arena.
        #[must_use]
        pub(crate) fn in_arena<'a>(&self, a: &'a crate::Arena) -> super::Task<'a> {
            super::Task {
                mark: a.str(&self.mark),
            }
        }
    }

    /// One node-bearing slot of an owned node, for [`Node::for_each_slot_mut`].
    #[non_exhaustive]
    pub enum SlotMut<'s> {
        /// A list of nodes.
        List(&'s mut Children),
        /// A single node.
        One(&'s mut Node),
        /// A free JSON field, named by its key, whose declared subpaths hold nodes.
        Json(&'s mut serde_json::Value, &'static str),
        /// Typed node metadata, whose nested values may contain nodes.
        Metadata(&'s mut Metadata),
        /// Typed citation locator with inline children.
        Locator(&'s mut CitationLocator),
    }

    // Generated from the schema field by field; `ast.md` documents each node.
    #[allow(missing_docs)]
    mod generated {
        include!(concat!(env!("OUT_DIR"), "/ast_owned_gen.rs"));
    }
    pub use generated::*;
    mod node_de;
}

/// One node-bearing slot of a node, for [`Node::for_each_slot_mut`].
#[allow(clippy::mut_mut)] // a list slot is replaced by a rebuilt slice, so its reference is lent mutably
#[non_exhaustive]
pub enum SlotMut<'s, 'a> {
    /// A list of nodes.
    List(&'s mut &'a mut [Node<'a>]),
    /// A single node.
    One(&'s mut Node<'a>),
    /// An opaque JSON field whose declared subpaths hold AST nodes.
    Json(&'s mut Option<&'a serde_json::Value>, &'static str),
}

// Generated from the schema field by field; `ast.md` documents each node.
// The accessors and conversions are emitted for every node type, so some have no caller.
#[allow(missing_docs, dead_code, clippy::wildcard_imports)]
pub(crate) mod generated {
    use super::*;

    include!(concat!(env!("OUT_DIR"), "/ast_gen.rs"));
    include!(concat!(env!("OUT_DIR"), "/ast_conv_gen.rs"));
}
pub use generated::*;

// Generated field lookups for the lint view: one closure per field keeps the generator uniform.
#[allow(clippy::wildcard_imports, clippy::redundant_closure)]
mod view_gen {
    use super::*;
    use crate::view::V;

    include!(concat!(env!("OUT_DIR"), "/ast_view_gen.rs"));
}
