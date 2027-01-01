//! Walks of a tree in document order, a node before the nodes inside it. The open lists wait in a `Vec`: a chain of
//! includes nests past the depth of one file, and the host sizes the stack on WASM.

use super::{Node, SlotMut, owned};

/// The lists of an extension node that a walk enters. Every other node gives all of its lists.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// The children and the fallback, as `for_each_child` does.
    Fields,
    /// The children alone.
    Children,
    /// The children and the named slots.
    Shown,
    /// The children, the fallback and the named slots.
    All,
}

/// A node whose lists a walk can keep. `f` gets true with a named slot.
pub(crate) trait Lists: Sized {
    fn lists<'r>(&'r self, view: View, f: &mut dyn FnMut(bool, &'r [Self]));
    fn lists_mut<'r>(&'r mut self, view: View, f: &mut dyn FnMut(bool, &'r mut [Self]));
}

macro_rules! extension_lists {
    ($children:expr, $fallback:expr, $slots:expr, $view:expr, $f:expr) => {{
        $f(false, $children);
        if matches!($view, View::Fields | View::All) {
            $f(false, $fallback);
        }
        if matches!($view, View::Shown | View::All) {
            for slot in $slots {
                $f(true, slot);
            }
        }
    }};
}

impl Lists for Node<'_> {
    fn lists<'r>(&'r self, view: View, f: &mut dyn FnMut(bool, &'r [Self])) {
        match self {
            Node::BlockExtension(e) => {
                let slots = e.slots.as_deref().unwrap_or_default();
                let slots = slots.iter().map(|s| &*s.nodes);
                extension_lists!(&*e.children, &*e.fallback, slots, view, f);
            }
            Node::InlineExtension(e) => {
                let slots = e.slots.as_deref().unwrap_or_default();
                let slots = slots.iter().map(|s| &*s.nodes);
                let fallback = e.fallback.as_deref().unwrap_or_default();
                extension_lists!(&*e.children, fallback, slots, view, f);
            }
            n if !n.has_other_slots() => f(false, n.children().unwrap_or_default()),
            n => n.for_each_child(&mut |child| f(false, std::slice::from_ref(child))),
        }
    }

    fn lists_mut<'r>(&'r mut self, view: View, f: &mut dyn FnMut(bool, &'r mut [Self])) {
        match self {
            Node::BlockExtension(e) => {
                let slots = e.slots.as_deref_mut().unwrap_or_default();
                let slots = slots.iter_mut().map(|s| &mut *s.nodes);
                extension_lists!(&mut *e.children, &mut *e.fallback, slots, view, f);
            }
            Node::InlineExtension(e) => {
                let slots = e.slots.as_deref_mut().unwrap_or_default();
                let slots = slots.iter_mut().map(|s| &mut *s.nodes);
                let fallback = e.fallback.as_deref_mut().unwrap_or_default();
                extension_lists!(&mut *e.children, fallback, slots, view, f);
            }
            n => n.for_each_slot_mut(&mut |slot| match slot {
                SlotMut::List(list) => f(false, list),
                SlotMut::One(node) => f(false, std::slice::from_mut(node)),
                SlotMut::Json(..) => {}
            }),
        }
    }
}

impl Lists for owned::Node {
    fn lists<'r>(&'r self, view: View, f: &mut dyn FnMut(bool, &'r [Self])) {
        match self {
            Self::BlockExtension(e) => {
                let slots = e.slots.iter().flatten().map(|s| &s.nodes[..]);
                extension_lists!(&e.children[..], &e.fallback[..], slots, view, f);
            }
            Self::InlineExtension(e) => {
                let slots = e.slots.iter().flatten().map(|s| &s.nodes[..]);
                let fallback = e.fallback.as_deref().unwrap_or_default();
                extension_lists!(&e.children[..], fallback, slots, view, f);
            }
            n => n.lend_children(&mut |child| f(false, std::slice::from_ref(child))),
        }
    }

    fn lists_mut<'r>(&'r mut self, view: View, f: &mut dyn FnMut(bool, &'r mut [Self])) {
        match self {
            Self::BlockExtension(e) => {
                let slots = e.slots.iter_mut().flat_map(owned::ExtensionSlots::iter_mut);
                let slots = slots.map(|s| &mut s.nodes[..]);
                extension_lists!(&mut e.children[..], &mut e.fallback[..], slots, view, f);
            }
            Self::InlineExtension(e) => {
                let slots = e.slots.iter_mut().flat_map(owned::ExtensionSlots::iter_mut);
                let slots = slots.map(|s| &mut s.nodes[..]);
                let fallback = e.fallback.as_deref_mut().unwrap_or_default();
                extension_lists!(&mut e.children[..], fallback, slots, view, f);
            }
            n => n.lend_slots_mut(&mut |slot| match slot {
                owned::SlotMut::List(list) => f(false, list),
                owned::SlotMut::One(node) => f(false, std::slice::from_mut(node)),
                _ => {}
            }),
        }
    }
}

/// The nodes a walk has not reached yet, the next list last, each list with the state its parent gave it.
pub(crate) struct Walk<'r, N, C> {
    open: Vec<(&'r [N], C)>,
}

impl<'r, N: Lists, C: Clone> Walk<'r, N, C> {
    pub(crate) fn new(nodes: &'r [N], state: C) -> Self {
        Self {
            open: vec![(nodes, state)],
        }
    }

    pub(crate) fn next(&mut self) -> Option<(&'r N, C)> {
        loop {
            let (nodes, state) = self.open.last_mut()?;
            let Some((node, rest)) = nodes.split_first() else {
                self.open.pop();
                continue;
            };
            let state = state.clone();
            if rest.is_empty() {
                self.open.pop();
            } else {
                *nodes = rest;
            }
            return Some((node, state));
        }
    }

    /// Visits what `node` holds next.
    pub(crate) fn enter(&mut self, node: &'r N, view: View, state: &C) {
        let at = self.open.len();
        node.lists(view, &mut |_, list| {
            if !list.is_empty() {
                self.open.push((list, state.clone()));
            }
        });
        reverse_from(&mut self.open, at);
    }

    /// Visits `nodes` next.
    pub(crate) fn list(&mut self, nodes: &'r [N], state: C) {
        self.open.push((nodes, state));
    }
}

/// [`Walk`] of a tree that it changes.
pub(crate) struct WalkMut<'r, N, C> {
    open: Vec<(std::slice::IterMut<'r, N>, C)>,
}

impl<'r, N: Lists, C: Clone> WalkMut<'r, N, C> {
    pub(crate) fn new(nodes: &'r mut [N], state: C) -> Self {
        Self {
            open: vec![(nodes.iter_mut(), state)],
        }
    }

    pub(crate) fn next(&mut self) -> Option<(&'r mut N, C)> {
        loop {
            let (nodes, state) = self.open.last_mut()?;
            if let Some(node) = nodes.next() {
                return Some((node, state.clone()));
            }
            self.open.pop();
        }
    }

    /// Visits what `node` holds next.
    pub(crate) fn enter(&mut self, node: &'r mut N, view: View, state: &C) {
        self.enter_apart(node, view, state, state);
    }

    /// [`Self::enter`] with a state of their own for the named slots.
    pub(crate) fn enter_apart(&mut self, node: &'r mut N, view: View, state: &C, slots: &C) {
        let at = self.open.len();
        node.lists_mut(view, &mut |slot, list| {
            if !list.is_empty() {
                let state = if slot { slots } else { state };
                self.open.push((list.iter_mut(), state.clone()));
            }
        });
        reverse_from(&mut self.open, at);
    }

    /// Visits the lists that `lists` gives next, the first of them first.
    pub(crate) fn lists(&mut self, state: &C, lists: impl FnOnce(&mut dyn FnMut(&'r mut [N]))) {
        let at = self.open.len();
        lists(&mut |list| self.open.push((list.iter_mut(), state.clone())));
        reverse_from(&mut self.open, at);
    }
}

/// Visits `nodes` and, below each node that `f` returns true for, what it holds.
pub(crate) fn visit<'r, N: Lists>(nodes: &'r [N], view: View, mut f: impl FnMut(&'r N) -> bool) {
    let mut walk = Walk::new(nodes, ());
    while let Some((node, ())) = walk.next() {
        if f(node) {
            walk.enter(node, view, &());
        }
    }
}

/// [`visit`] of a tree that `f` changes; the walk enters the node that `f` leaves.
pub(crate) fn visit_mut<N: Lists>(
    nodes: &mut [N],
    view: View,
    mut f: impl FnMut(&mut N) -> bool,
) {
    let mut walk = WalkMut::new(nodes, ());
    while let Some((node, ())) = walk.next() {
        if f(node) {
            walk.enter(node, view, &());
        }
    }
}

/// Whether `f` holds for a node at or below `nodes`.
pub(crate) fn any<N: Lists>(nodes: &[N], view: View, mut f: impl FnMut(&N) -> bool) -> bool {
    let mut walk = Walk::new(nodes, ());
    while let Some((node, ())) = walk.next() {
        if f(node) {
            return true;
        }
        walk.enter(node, view, &());
    }
    false
}

/// Puts the entries from `at` on so that the first of them comes off the end first.
pub(crate) fn reverse_from<T>(open: &mut [T], at: usize) {
    if let Some(added) = open.get_mut(at..) {
        added.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::{View, Walk, WalkMut, any};
    use crate::Arena;
    use crate::ast::{BlockExtension, ExtensionSlot, Node, Text};

    fn text<'a>(arena: &'a Arena, value: &'a str) -> Node<'a> {
        Node::Text(arena.alloc(Text {
            value,
            ..Default::default()
        }))
    }

    fn nodes(arena: &Arena) -> &mut [Node<'_>] {
        let slot = ExtensionSlot {
            name: "s",
            nodes: arena.one(text(arena, "slot")),
        };
        let extension = Node::BlockExtension(arena.alloc(BlockExtension {
            children: arena.fill([text(arena, "a"), text(arena, "b")].into_iter()),
            fallback: arena.one(text(arena, "fallback")),
            slots: Some(arena.slice([slot].into_iter())),
            ..Default::default()
        }));
        arena.fill([extension, text(arena, "end")].into_iter())
    }

    #[test]
    fn each_view_gives_its_lists_in_document_order() {
        let arena = Arena::new();
        for (view, expected) in [
            (View::Fields, "a b fallback end"),
            (View::Children, "a b end"),
            (View::Shown, "a b slot end"),
            (View::All, "a b fallback slot end"),
        ] {
            let nodes = nodes(&arena);
            let mut read = Vec::new();
            let mut walk = Walk::new(nodes, ());
            while let Some((node, ())) = walk.next() {
                if let Node::Text(t) = node {
                    read.push(t.value);
                }
                walk.enter(node, view, &());
            }
            assert_eq!(read.join(" "), expected);
            let has_slot = any(nodes, view, |n| matches!(n, Node::Text(t) if t.value == "slot"));
            assert_eq!(has_slot, expected.contains("slot"));

            let mut changed = Vec::new();
            let mut walk = WalkMut::new(nodes, 0);
            while let Some((node, level)) = walk.next() {
                if let Node::Text(t) = &*node {
                    changed.push((t.value, level));
                }
                walk.enter_apart(node, view, &(level + 1), &9);
            }
            let values: Vec<_> = changed.iter().map(|(value, _)| *value).collect();
            assert_eq!(values.join(" "), expected);
            for (value, level) in changed {
                let own = match value {
                    "slot" => 9,
                    "end" => 0,
                    _ => 1,
                };
                assert_eq!(level, own, "{value}");
            }
        }
    }
}
