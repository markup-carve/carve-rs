//! Conversions of a tree that nests past the depth of one file, as the tree of a chain of includes does (C2-A-171).
//! They recurse once per level. WASM builds, where the host sizes the stack, convert a deep tree in parts: a list
//! some levels below another is left out of the conversion around it and put in its place afterwards.

use super::{Document, Node, owned, owned_nodes};
use crate::Arena;
use crate::hash::{AddrMap, AddrSet};
use crate::owned_str::{Converted, Texts};
use serde::Serialize;
use std::cell::{Cell, RefCell};

/// The levels one conversion recurses over.
const LEVELS: usize = 64;

/// Whether deep trees are converted in parts.
pub(super) const IN_PARTS: bool = cfg!(target_family = "wasm");

/// The field of a node that holds a list.
#[derive(Clone, Copy)]
pub(super) enum Key<'r> {
    Children,
    /// The children of an include or an inline extension, or a fallback: no part starts there.
    Whole(&'static str),
    Slot(&'r str),
}

/// A list of nodes in a tree, and where it stands.
pub(super) struct List<'r, N> {
    pub(super) nodes: &'r [N],
    /// The list the node of this one stands in, by its number.
    around: usize,
    /// The place of that node in it.
    at: usize,
    key: Key<'r>,
    /// The levels since the last part.
    level: usize,
}

impl<N> List<'_, N> {
    /// Whether a part starts here.
    pub(super) const fn is_part(&self) -> bool {
        self.level == 0
    }

    fn addr(&self) -> usize {
        self.nodes.as_ptr().addr()
    }
}

/// A node family with its lists that nest on.
pub(super) trait Lists: Sized {
    fn each<'r>(&'r self, f: &mut dyn FnMut(Key<'r>, &'r [Self]));
}

impl Lists for Node<'_> {
    fn each<'r>(&'r self, f: &mut dyn FnMut(Key<'r>, &'r [Self])) {
        let slots = match self {
            Node::BlockExtension(e) => {
                f(Key::Whole("fallback"), e.fallback);
                e.slots.as_deref()
            }
            Node::InlineExtension(e) => {
                f(Key::Whole("fallback"), e.fallback.as_deref().unwrap_or_default());
                e.slots.as_deref()
            }
            Node::Include(i) => {
                f(Key::Whole("children"), i.children.as_deref().unwrap_or_default());
                return;
            }
            _ => None,
        };
        for slot in slots.unwrap_or_default() {
            f(Key::Slot(slot.name), slot.nodes);
        }
        f(Key::Children, self.children().unwrap_or_default());
    }
}

impl Lists for owned::Node {
    fn each<'r>(&'r self, f: &mut dyn FnMut(Key<'r>, &'r [Self])) {
        let slots = match self {
            Self::BlockExtension(e) => {
                f(Key::Whole("fallback"), &e.fallback);
                e.slots.as_ref()
            }
            Self::InlineExtension(e) => {
                f(Key::Whole("fallback"), e.fallback.as_deref().unwrap_or_default());
                e.slots.as_ref()
            }
            Self::Include(i) => {
                f(Key::Whole("children"), i.children.as_deref().unwrap_or_default());
                return;
            }
            _ => None,
        };
        for slot in slots.into_iter().flat_map(owned::ExtensionSlots::iter) {
            f(Key::Slot(slot.name()), &slot.nodes);
        }
        f(Key::Children, self.children().map_or(&[], |c| c));
    }
}

/// The lists of the tree, a list before the lists in it; the first is `nodes`. Empty where one conversion holds all.
pub(super) fn lists<N: Lists>(nodes: &[N]) -> Vec<List<'_, N>> {
    if !is_deep(nodes) {
        return Vec::new();
    }
    let mut lists = vec![List {
        nodes,
        around: 0,
        at: 0,
        key: Key::Children,
        level: 0,
    }];
    let mut next = 0;
    while let Some(&List { nodes, level, .. }) = lists.get(next) {
        for (at, n) in nodes.iter().enumerate() {
            n.each(&mut |key, nodes| {
                if !nodes.is_empty() {
                    let starts = level + 1 >= LEVELS && matches!(key, Key::Children);
                    lists.push(List {
                        nodes,
                        around: next,
                        at,
                        key,
                        level: if starts { 0 } else { level + 1 },
                    });
                }
            });
        }
        next += 1;
    }
    lists
}

fn is_deep<N: Lists>(nodes: &[N]) -> bool {
    let mut open = vec![(nodes, 1)];
    while let Some((nodes, level)) = open.pop() {
        if level > LEVELS {
            return true;
        }
        for n in nodes {
            n.each(&mut |_, nodes| open.push((nodes, level + 1)));
        }
    }
    false
}

impl Document<'_> {
    /// The owned copy of the tree with the files `a` keeps for its positions.
    pub(crate) fn owned_deep(&self, a: &Arena) -> owned::Document {
        self.owned_deep_with(Texts::of_arena(a))
    }

    /// The owned copy of the tree; its positions name no files.
    pub(crate) fn owned_deep_without_files(&self) -> owned::Document {
        self.owned_deep_with(Texts::NONE)
    }

    fn owned_deep_with(&self, texts: Texts<'_>) -> owned::Document {
        if IN_PARTS {
            self.owned_in_parts(texts)
        } else {
            self.owned_with(&texts)
        }
    }

    fn owned_in_parts(&self, texts: Texts<'_>) -> owned::Document {
        let done = Converted::default();
        let texts = texts.with_converted(&done);
        convert_parts(&lists(self.children), &done, &texts);
        self.owned_with(&texts)
    }
}

/// Converts the lists that are parts, the innermost first.
fn convert_parts(lists: &[List<'_, Node<'_>>], done: &Converted, texts: &Texts<'_>) {
    for list in lists.iter().rev().filter(|l| l.is_part()) {
        let nodes = owned_nodes(list.nodes, texts);
        done.borrow_mut().insert(list.addr(), nodes);
    }
}

impl Node<'_> {
    /// The owned copy of the node with the files `a` keeps for its positions.
    pub(crate) fn owned_deep(&self, a: &Arena) -> owned::Node {
        self.owned_deep_with(Texts::of_arena(a))
    }

    /// The owned copy of the node; its positions name no files.
    pub(crate) fn owned_deep_without_files(&self) -> owned::Node {
        self.owned_deep_with(Texts::NONE)
    }

    fn owned_deep_with(&self, texts: Texts<'_>) -> owned::Node {
        if IN_PARTS {
            self.owned_in_parts(texts)
        } else {
            self.owned_with(&texts)
        }
    }

    fn owned_in_parts(&self, texts: Texts<'_>) -> owned::Node {
        let done = Converted::default();
        let texts = texts.with_converted(&done);
        // The first list is the node itself.
        convert_parts(lists(std::slice::from_ref(self)).get(1..).unwrap_or_default(), &done, &texts);
        self.owned_with(&texts)
    }
}

impl owned::Document {
    /// The tree copied into an arena.
    pub(crate) fn in_arena_deep<'a>(&self, a: &'a Arena) -> Document<'a> {
        if IN_PARTS {
            self.in_arena_in_parts(a)
        } else {
            self.in_arena(a)
        }
    }

    fn in_arena_in_parts<'a>(&self, a: &'a Arena) -> Document<'a> {
        let lists = lists(&self.children);
        if lists.is_empty() {
            return self.in_arena(a);
        }
        let leaving = Leaving::over(&lists);
        let children = arena_parts(&lists, a);
        let mut document = self.in_arena(a);
        drop(leaving);
        document.children = children;
        document
    }
}

/// A node list copied into an arena.
pub(crate) fn nodes_in_arena<'a>(nodes: &[owned::Node], a: &'a Arena) -> &'a mut [Node<'a>] {
    if !IN_PARTS {
        return a.nodes_from(nodes);
    }
    let lists = lists(nodes);
    if lists.is_empty() {
        return a.nodes_from(nodes);
    }
    let _leaving = Leaving::over(&lists);
    arena_parts(&lists, a)
}

impl owned::Node {
    /// The node copied into an arena.
    pub(crate) fn in_arena_deep<'a>(&self, a: &'a Arena) -> Node<'a> {
        if IN_PARTS {
            self.in_arena_in_parts(a)
        } else {
            self.in_arena(a)
        }
    }

    fn in_arena_in_parts<'a>(&self, a: &'a Arena) -> Node<'a> {
        let lists = lists(std::slice::from_ref(self));
        let leaving = Leaving::over(&lists);
        let copy = arena_parts(&lists, a).first_mut();
        let copy = copy.map(|node| std::mem::replace(node, Node::Text(a.alloc(super::Text::default()))));
        drop(leaving);
        // One copy holds the whole node.
        copy.unwrap_or_else(|| self.in_arena(a))
    }
}

/// The copy of the first list with all it holds. Runs while the parts are left out of the copies around them.
fn arena_parts<'a>(lists: &[List<'_, owned::Node>], a: &'a Arena) -> &'a mut [Node<'a>] {
    let mut copies: Vec<&'a mut [Node<'a>]> = Vec::with_capacity(lists.len());
    for part in lists {
        copies.push(if part.is_part() {
            a.copies(part.nodes)
        } else {
            &mut []
        });
    }
    for number in (1..lists.len()).rev() {
        if lists.get(number).is_some_and(List::is_part)
            && let Some(copy) = copies.get_mut(number).map(std::mem::take)
            && let Some(node) = arena_place(lists, &mut copies, number)
        {
            node.set_children(copy);
        }
    }
    copies.first_mut().map(std::mem::take).unwrap_or_default()
}

/// The copy of a child list. The outermost call copies the parts from the inside out; the copy of the list around a
/// part then takes it over.
pub(super) fn clone_children(nodes: &[owned::Node]) -> owned::Children {
    if CLONING.get() {
        let done = CLONED.with_borrow_mut(|done| done.remove(&nodes.as_ptr().addr()));
        return done.unwrap_or_else(|| nodes.iter().cloned().collect());
    }
    if IN_PARTS {
        clone_in_parts(nodes)
    } else {
        nodes.iter().cloned().collect()
    }
}

fn clone_in_parts(nodes: &[owned::Node]) -> owned::Children {
    let _cloning = crate::scoped::set(&CLONING, true);
    let mut copy = owned::Children::new();
    for part in lists(nodes).iter().rev().filter(|l| l.is_part()) {
        copy = part.nodes.iter().cloned().collect();
        if part.addr() != nodes.as_ptr().addr() {
            CLONED.with_borrow_mut(|done| done.insert(part.addr(), std::mem::take(&mut copy)));
        }
    }
    if copy.is_empty() {
        // One copy holds the whole tree.
        return nodes.iter().cloned().collect();
    }
    copy
}

thread_local! {
    /// Whether a copy of a child list runs, and the parts of it that no list has taken over yet.
    static CLONING: Cell<bool> = const { Cell::new(false) };
    static CLONED: RefCell<AddrMap<usize, owned::Children>> = RefCell::default();
    /// The addresses of the lists that the running conversion leaves out.
    static LEFT_OUT: RefCell<AddrSet<usize>> = RefCell::default();
    static LEAVES_OUT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the running conversion leaves this child list out.
pub(crate) fn left_out(addr: usize) -> bool {
    cfg!(any(test, target_family = "wasm"))
        && LEAVES_OUT.get()
        && LEFT_OUT.with_borrow(|lists| lists.contains(&addr))
}

/// `serialize_with` of the required `children` slot of the arena nodes. Serde hides the field behind a
/// temporary, so the list goes on as a newtype: a fingerprint knows it by its address. JSON writes the list alone.
#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde calls
pub(crate) fn serialize_children<S: serde::Serializer>(
    nodes: &&mut [Node<'_>],
    s: S,
) -> Result<S::Ok, S::Error> {
    if left_out(nodes.as_ptr().addr()) {
        let none: [Node<'_>; 0] = [];
        return none.serialize(s);
    }
    let list: &[Node<'_>] = nodes;
    s.serialize_newtype_struct("Children", list)
}

/// The parts are left out of the conversions around them until this is dropped.
pub(super) struct Leaving;

impl Leaving {
    pub(super) fn over<N>(lists: &[List<'_, N>]) -> Self {
        LEFT_OUT.set(lists.iter().filter(|l| l.is_part()).map(List::addr).collect());
        LEAVES_OUT.set(true);
        Self
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        LEAVES_OUT.set(false);
        LEFT_OUT.take();
    }
}

/// The part around the list `number`, and the steps from it down to the list: the place of a node in a list and the
/// field of that node.
pub(super) fn steps<'r, N>(lists: &[List<'r, N>], number: usize) -> Option<(usize, Vec<(usize, Key<'r>)>)> {
    let mut steps = Vec::with_capacity(LEVELS);
    let mut list = lists.get(number)?;
    loop {
        steps.push((list.at, list.key));
        let around = list.around;
        list = lists.get(around)?;
        if list.is_part() {
            steps.reverse();
            return Some((around, steps));
        }
    }
}

/// The node that holds the list `number`, in the copy of the part around it.
fn arena_place<'v, 'a>(
    lists: &[List<'_, owned::Node>],
    copies: &'v mut [&'a mut [Node<'a>]],
    number: usize,
) -> Option<&'v mut Node<'a>> {
    let (part, steps) = steps(lists, number)?;
    let (last, above) = steps.split_last()?;
    let mut nodes: &mut [Node<'a>] = copies.get_mut(part)?;
    for (at, key) in above {
        nodes = arena_list(nodes.get_mut(*at)?, *key)?;
    }
    nodes.get_mut(last.0)
}

/// The list a node holds in the field.
fn arena_list<'v, 'a>(node: &'v mut Node<'a>, key: Key<'_>) -> Option<&'v mut [Node<'a>]> {
    match (key, node) {
        (Key::Slot(name), Node::BlockExtension(e)) => arena_slot(e.slots.as_deref_mut()?, name),
        (Key::Slot(name), Node::InlineExtension(e)) => arena_slot(e.slots.as_deref_mut()?, name),
        (Key::Whole("fallback"), Node::BlockExtension(e)) => Some(e.fallback),
        (Key::Whole("fallback"), Node::InlineExtension(e)) => e.fallback.as_deref_mut(),
        (_, node) => node.children_mut(),
    }
}

fn arena_slot<'v, 'a>(slots: &'v mut [super::ExtensionSlot<'a>], name: &str) -> Option<&'v mut [Node<'a>]> {
    slots.iter_mut().find(|slot| slot.name == name).map(|slot| &mut *slot.nodes)
}

#[cfg(test)]
mod tests {
    use super::{CLONED, Document, LEVELS, Texts, clone_in_parts, lists, owned};
    use crate::hash::AddrMap;
    use crate::ast::owned::wire::{arena_to_value, in_parts, node_from_value, node_in_parts};
    use crate::{Arena, RenderOptions};

    /// Nested nodes that hold lists in every place a part can stand in, with nodes on both sides.
    fn source(levels: usize) -> String {
        let quotes = "> ".repeat(levels.min(150));
        let divs = |mark: &str| {
            let fences: Vec<String> =
                (0..levels.min(150)).map(|i| format!("{} {mark}\n", ":".repeat(200 - i))).collect();
            fences.concat()
        };
        format!(
            "{quotes}a *b*\n{quotes}\n{quotes}- c\n\nd\n\n{}[\"{}x{}\"](u)\n\n{}",
            divs("note \"T *t*\""),
            "[".repeat(150),
            "]{.x}".repeat(150),
            "end\n"
        )
    }

    /// Puts the tree into an include in quotes, past the limits of one file.
    fn include_in_quotes<'a>(doc: &mut Document<'a>, arena: &'a Arena) {
        let children = std::mem::take(&mut doc.children);
        let include = crate::ast::Include {
            file: Some("f.crv"),
            children: Some(children),
            ..Default::default()
        };
        let mut nodes = arena.one(crate::ast::Node::Include(arena.alloc(include)));
        for _ in 0..30 {
            let quote = crate::ast::BlockQuote {
                children: nodes,
                ..Default::default()
            };
            nodes = arena.one(crate::ast::Node::BlockQuote(arena.alloc(quote)));
        }
        doc.children = nodes;
    }

    fn nodes_in_parts_are_the_same(doc: &Document<'_>, copy: &owned::Document, arena: &Arena) -> serde_json::Result<()> {
        let back = Arena::new();
        for (node, owned) in doc.children.iter().zip(&copy.children) {
            assert_eq!(&node.owned_in_parts(Texts::of_arena(arena)), owned);
            assert_eq!(owned.in_arena_in_parts(&back), owned.in_arena(&back));
            let whole = owned::to_value(owned)?;
            assert_eq!(node_in_parts(owned)?, whole);
            assert_eq!(&node_from_value(whole)?, owned);
        }
        Ok(())
    }

    #[test]
    fn a_conversion_in_parts_gives_the_same_tree() -> serde_json::Result<()> {
        for levels in [1, LEVELS - 2, LEVELS - 1, LEVELS, LEVELS + 1, 2 * LEVELS, 150] {
            let source = source(levels);
            let arena = Arena::for_input(&source);
            let Ok(mut doc) = crate::parse_resolved_in(&source, &RenderOptions::default(), &arena) else {
                return Err(serde::ser::Error::custom("the source does not parse"));
            };
            for _ in 0..levels / 20 {
                include_in_quotes(&mut doc, &arena);
            }
            assert!(lists(doc.children).iter().filter(|l| l.is_part()).count() > usize::from(levels >= LEVELS));
            let whole = serde_json::to_value(&doc)?;
            let parts = in_parts(doc.children, |n| serde_json::to_value(n), || serde_json::to_value(&doc))?;
            assert_eq!(parts, whole);
            assert_eq!(arena_to_value(&doc)?, whole);
            let copy = doc.owned_in(&arena);
            assert_eq!(doc.owned_in_parts(Texts::of_arena(&arena)), copy);
            assert_eq!(clone_in_parts(&copy.children), copy.children);
            assert!(CLONED.with_borrow(AddrMap::is_empty));
            let whole = owned::to_value(&copy)?;
            let parts = in_parts(&copy.children, owned::to_value, || owned::to_value(&copy))?;
            assert_eq!(parts, whole);
            let back = Arena::new();
            assert_eq!(copy.in_arena_in_parts(&back), copy.in_arena(&back));
            nodes_in_parts_are_the_same(&doc, &copy, &arena)?;
        }
        Ok(())
    }
}
