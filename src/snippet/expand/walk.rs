//! The walk of the expansion. It keeps what is open in a list and not on the stack: a chain of includes nests past
//! the depth of one file (C2-A-171), and the host sizes the stack on WASM.

use super::work::Placement;
use super::{Node, Origin, Pass, PathMode, SlotMut, TreeKind, UseSite, ast, take};
use crate::ast::ExtensionSlot;
use std::slice::IterMut;

/// What is open around the walk, innermost last.
enum Open<'r, 'a> {
    /// The nodes still to visit.
    Nodes(IterMut<'r, Node<'a>>),
    /// The file around an include, which goes on after its children.
    File(Option<String>),
    /// Whether the extension that holds a fallback stands in one itself.
    Core(bool),
    Json(Field<'r, 'a>),
}

/// A JSON field, read after the nodes in front of it.
struct Field<'r, 'a> {
    /// The node that holds it, where a caption may mirror that node.
    node: Option<usize>,
    slot: SlotMut<'r, 'a>,
    ty: &'static str,
}

/// The nodes for one use.
struct Placed<'a> {
    placement: Placement<'a>,
    /// Where the use stood, for a render that keeps the authored places.
    site: Option<UseSite>,
}

impl Placed<'_> {
    /// Adds where each node stands for a use that stood at `own`.
    fn origins(&self, own: Origin, out: &mut Vec<Origin>) {
        let Placement { nodes, origins } = &self.placement;
        // A wrapper or a spelled use stands for the use; an unwrapped copy for its definition.
        if let Some(from) = origins
            && from.len() == nodes.len()
        {
            out.extend(from);
            return;
        }
        let used = match (own, self.site) {
            (Origin::Authored(index), Some(site)) => Origin::Used { index, site },
            _ => own,
        };
        out.extend(nodes.iter().map(|_| used));
    }
}

/// The nodes for each use below a node, by its address. They go into the lists after the walk, which borrows the lists.
type Uses<'a> = Vec<(usize, Option<Placed<'a>>)>;

/// Opens the lists pushed from `at` on in their own order.
fn in_order(open: &mut [impl Sized], at: usize) {
    if let Some(added) = open.get_mut(at..) {
        added.reverse();
    }
}

impl<'a> Pass<'a, '_> {
    /// Expands the uses in the list, or plans them, in document order.
    #[allow(clippy::mut_mut)] // a list with a use is rebuilt into a new arena slice
    pub(super) fn walk_list(&mut self, list: &mut &'a mut [Node<'a>]) {
        let mut own = Vec::new();
        for (i, n) in list.iter_mut().enumerate() {
            if self.planning.is_some() {
                self.plan_node(n);
            }
            match n {
                Node::SnippetUse(_) if self.planning.is_some() => {}
                Node::SnippetUse(u) => own.push((i, self.expanded(u))),
                _ => self.walk_below(n),
            }
        }
        if !own.is_empty() {
            let mut own = own.into_iter().peekable();
            self.rebuild(list, None, |i, _| {
                own.next_if(|(at, _)| *at == i).map(|(_, placed)| placed)
            });
        }
    }

    /// Expands the uses below the node.
    fn walk_below(&mut self, node: &mut Node<'a>) {
        let mut uses = Uses::new();
        let mut open = Vec::new();
        let mut rest = IterMut::default();
        self.descend(node, &mut rest, &mut open);
        loop {
            while let Some(n) = rest.next() {
                if self.planning.is_some() {
                    self.plan_node(n);
                }
                match n {
                    Node::SnippetUse(_) if self.planning.is_some() => {}
                    Node::SnippetUse(u) => {
                        let addr = std::ptr::from_ref(&**u).addr();
                        let placed = self.expanded(u);
                        uses.push((addr, Some(placed)));
                    }
                    _ => self.descend(n, &mut rest, &mut open),
                }
            }
            let Some(last) = open.pop() else { break };
            rest = self.close(last);
        }
        if !uses.is_empty() {
            self.splice(node, uses);
        }
    }

    /// Goes on with the nodes in `n`, and with `rest` after them.
    fn descend<'r>(
        &mut self,
        n: &'r mut Node<'a>,
        rest: &mut IterMut<'r, Node<'a>>,
        open: &mut Vec<Open<'r, 'a>>,
    ) {
        if matches!(n, Node::SnippetDefinition(_)) {
            return;
        }
        if self.has_slots(n) {
            open.push(Open::Nodes(std::mem::take(rest)));
            self.open_slots(n, open);
            return;
        }
        let inner = n.children_mut().unwrap_or_default().iter_mut();
        if inner.len() > 0 {
            let outer = std::mem::replace(rest, inner);
            if outer.len() > 0 {
                open.push(Open::Nodes(outer));
            }
        }
    }

    /// Whether the walk needs more of the node than its children: another slot, a JSON field or the file of an include.
    fn has_slots(&self, n: &Node<'a>) -> bool {
        self.settings.origins || matches!(n, Node::Include(_)) || n.has_other_slots()
    }

    /// Ends what was open last. Returns the nodes that go on from there.
    fn close<'r>(&mut self, last: Open<'r, 'a>) -> IterMut<'r, Node<'a>> {
        match last {
            Open::Nodes(nodes) => return nodes,
            Open::File(file) => self.file = file,
            Open::Core(core) => self.core = core,
            Open::Json(field) => self.walk_field(field),
        }
        IterMut::default()
    }

    /// Opens every slot of the node, the first one innermost.
    fn open_slots<'r>(&mut self, n: &'r mut Node<'a>, open: &mut Vec<Open<'r, 'a>>) {
        let addr = n.payload_addr();
        let at = open.len();
        match n {
            Node::Include(i) => self.open_include(i, open),
            Node::BlockExtension(e) => {
                self.side.extensions = true;
                open.push(Open::Nodes(e.children.iter_mut()));
                self.open_named_slots(e.name, e.slots.as_deref_mut(), open);
                self.open_fallback(e.fallback, open);
                let slot = SlotMut::Json(&mut e.metadata, "metadata");
                self.open_json(Some(addr), slot, "block_extension", open);
            }
            Node::InlineExtension(e) => {
                self.side.extensions = true;
                open.push(Open::Nodes(e.children.iter_mut()));
                self.open_named_slots(e.name, e.slots.as_deref_mut(), open);
                if let Some(fallback) = e.fallback.as_deref_mut() {
                    self.open_fallback(fallback, open);
                }
                let slot = SlotMut::Json(&mut e.metadata, "metadata");
                self.open_json(Some(addr), slot, "inline_extension", open);
            }
            _ => {
                let ty = n.type_name();
                n.for_each_slot_mut(&mut |slot| match slot {
                    SlotMut::List(list) => open.push(Open::Nodes(list.iter_mut())),
                    SlotMut::One(node) => {
                        open.push(Open::Nodes(std::slice::from_mut(node).iter_mut()));
                    }
                    SlotMut::Json(..) => self.open_json(Some(addr), slot, ty, open),
                });
            }
        }
        in_order(open, at);
    }

    fn expanded(&mut self, u: &mut ast::SnippetUse<'a>) -> Placed<'a> {
        let site = self.keeps_origins().then(|| UseSite {
            pos: u.pos,
            file: self.file.as_deref().map(|f| self.side.kept.file_index(f)),
        });
        let nodes = self.place_use(u);
        let origins = self.placed.take();
        Placed {
            placement: Placement { nodes, origins },
            site,
        }
    }

    /// The caption shows in the children; only a returned view keeps the original too.
    fn open_include<'r>(&mut self, i: &'r mut ast::Include<'a>, open: &mut Vec<Open<'r, 'a>>) {
        let mut caption = i.caption.as_deref_mut();
        if let Some(children) = i.children.as_deref_mut() {
            if let Some(original) = caption.as_deref() {
                self.match_caption(original, children);
            }
            let outer = std::mem::replace(&mut self.file, i.file.map(str::to_string));
            open.push(Open::Nodes(children.iter_mut()));
            open.push(Open::File(outer));
            caption = caption.filter(|_| self.settings.tree == TreeKind::OwnedView);
        }
        open.extend(caption.map(|c| Open::Nodes(std::slice::from_mut(c).iter_mut())));
        self.open_json(
            None,
            SlotMut::Json(&mut i.metadata, "metadata"),
            "include",
            open,
        );
    }

    /// C2-X-020: the named slots in declared order.
    fn open_named_slots<'r>(
        &self,
        name: &str,
        slots: Option<&'r mut [ExtensionSlot<'a>]>,
        open: &mut Vec<Open<'r, 'a>>,
    ) {
        let Some(slots) = slots else { return };
        let order = self.declared.ordered(name, slots.iter().map(|s| s.name));
        let mut slots: Vec<_> = slots.iter_mut().collect();
        slots.sort_by_cached_key(|slot| order.iter().position(|name| *name == slot.name));
        open.extend(
            slots
                .into_iter()
                .map(|slot| Open::Nodes(slot.nodes.iter_mut())),
        );
    }

    /// The nodes of a fallback stand between the entry of the state and its return.
    fn open_fallback<'r>(&mut self, fallback: &'r mut [Node<'a>], open: &mut Vec<Open<'r, 'a>>) {
        self.fallbacks |= !fallback.is_empty();
        open.push(Open::Core(true));
        open.push(Open::Nodes(fallback.iter_mut()));
        open.push(Open::Core(self.core));
    }

    /// Only a public view expands the uses in JSON fields.
    fn open_json<'r>(
        &self,
        node: Option<usize>,
        slot: SlotMut<'r, 'a>,
        ty: &'static str,
        open: &mut Vec<Open<'r, 'a>>,
    ) {
        if self.settings.origins {
            open.push(Open::Json(Field { node, slot, ty }));
        }
    }

    fn walk_field(&mut self, field: Field<'_, 'a>) {
        match (field.node, field.slot) {
            (Some(addr), slot) => self.mirror_field(addr, slot, field.ty),
            (None, SlotMut::Json(value, root)) => self.walk_json_field(value, field.ty, root),
            (None, _) => {}
        }
    }

    /// Puts the nodes for each use below the node in its place.
    fn splice(&mut self, node: &mut Node<'a>, mut uses: Uses<'a>) {
        uses.sort_unstable_by_key(|(addr, _)| *addr);
        let at = |uses: &Uses<'a>, n: &Node<'a>| {
            uses.binary_search_by_key(&n.payload_addr(), |(addr, _)| *addr)
        };
        let mut left = uses.len();
        let mut open = Vec::new();
        lists(node, &mut open);
        in_order(&mut open, 0);
        while let Some(list) = open.pop() {
            let is_placed = |n: &&Node<'a>| matches!(n, Node::SnippetUse(_)) && at(&uses, n).is_ok();
            let here = list.iter().filter(is_placed).count();
            left -= here;
            let mut copied = Vec::new();
            if here > 0 {
                let copied = (left > 0).then_some(&mut copied);
                self.rebuild(list, copied, |_, n| {
                    at(&uses, n).ok().and_then(|i| uses.get_mut(i)?.1.take())
                });
            }
            if left == 0 {
                break;
            }
            let at = open.len();
            for (i, n) in list.iter_mut().enumerate() {
                // A copy is complete. Another walk of it would repeat for each definition around it.
                if copied.get(i) != Some(&true) {
                    lists(n, &mut open);
                }
            }
            in_order(&mut open, at);
        }
        debug_assert_eq!(left, 0);
    }

    /// Fills the list with the nodes for its uses. `copied` gets for each node whether it stands for a use.
    #[allow(clippy::mut_mut)] // the expanded list replaces the arena slice
    fn rebuild(
        &mut self,
        list: &mut &'a mut [Node<'a>],
        mut copied: Option<&mut Vec<bool>>,
        mut placed: impl FnMut(usize, &Node<'a>) -> Option<Placed<'a>>,
    ) {
        let mut origins = self.keeps_origins().then(|| Vec::with_capacity(list.len()));
        let before = origins.as_ref().and_then(|_| self.side.kept.take(list));
        let mut out = Vec::with_capacity(list.len());
        for (i, n) in list.iter_mut().enumerate() {
            let placed = match n {
                Node::SnippetUse(_) => placed(i, n),
                _ => None,
            };
            if let Some(origins) = &mut origins {
                let own = before
                    .as_ref()
                    .and_then(|b| b.get(i).copied())
                    .unwrap_or(Origin::Authored(i));
                match &placed {
                    Some(placed) => placed.origins(own, origins),
                    None => origins.push(own),
                }
            }
            let from = out.len();
            let is_copy = placed.is_some();
            match placed {
                Some(Placed { placement, .. }) => out.extend(placement.nodes),
                None => out.push(take(self.arena, n)),
            }
            if let Some(copied) = copied.as_deref_mut() {
                copied.extend((from..out.len()).map(|_| is_copy));
            }
        }
        *list = self.arena.fill(out.into_iter());
        if let Some(origins) = origins {
            self.side.kept.set(list, origins);
        }
    }

    /// A render view tracks its own provenance; only a render keeps the authored places.
    pub(super) fn keeps_origins(&self) -> bool {
        !self.settings.origins && self.settings.paths == PathMode::Keep
    }
}

/// Every list of a node that the walk visits, in document order.
#[allow(clippy::mut_mut)] // a list with a use is rebuilt into a new arena slice
fn lists<'r, 'a>(n: &'r mut Node<'a>, open: &mut Vec<&'r mut &'a mut [Node<'a>]>) {
    if !n.has_other_slots() && n.children().is_none_or(<[_]>::is_empty) {
        return;
    }
    let slots = match n {
        Node::SnippetDefinition(_) => return,
        Node::BlockExtension(e) => {
            open.push(&mut e.children);
            open.push(&mut e.fallback);
            e.slots.as_deref_mut()
        }
        Node::InlineExtension(e) => {
            open.push(&mut e.children);
            open.extend(&mut e.fallback);
            e.slots.as_deref_mut()
        }
        _ => {
            n.for_each_slot_mut(&mut |slot| match slot {
                SlotMut::List(list) => open.push(list),
                // A caption, whose slots are lists.
                SlotMut::One(node) => lists(node, open),
                SlotMut::Json(..) => {}
            });
            return;
        }
    };
    open.extend(slots.into_iter().flatten().map(|slot| &mut slot.nodes));
}

#[cfg(test)]
mod tests {
    use crate::Arena;
    use crate::ast::{
        BlockExtension, BlockQuote, Document, Include, Node, SnippetDefinition, SnippetUse, Text,
    };
    use crate::snippet::expand::{PathMode, Settings, TreeKind, expand};

    const LEVELS: usize = 10_000;

    fn snippet_use<'a>(arena: &'a Arena, name: &'a str) -> Node<'a> {
        Node::SnippetUse(arena.alloc(SnippetUse {
            name,
            ..Default::default()
        }))
    }

    /// Quotes, includes and fallbacks in each other, each with a use behind the inner one.
    fn chain(arena: &Arena) -> Document<'_> {
        let mut nodes = arena.one(snippet_use(arena, "v"));
        for level in 0..LEVELS {
            let node = match level % 100 {
                0 => Node::Include(arena.alloc(Include {
                    file: Some("f.crv"),
                    children: Some(nodes),
                    ..Default::default()
                })),
                1 => Node::BlockExtension(arena.alloc(BlockExtension {
                    fallback: nodes,
                    ..Default::default()
                })),
                _ => Node::BlockQuote(arena.alloc(BlockQuote {
                    children: nodes,
                    ..Default::default()
                })),
            };
            nodes = arena.fill([node, snippet_use(arena, "gone")].into_iter());
        }
        let text = |value| {
            Node::Text(arena.alloc(Text {
                value,
                ..Default::default()
            }))
        };
        let definition = SnippetDefinition {
            name: "v",
            children: arena.one(text("X")),
            ..Default::default()
        };
        let definition = Node::SnippetDefinition(arena.alloc(definition));
        let mut nodes = vec![
            definition,
            Node::BlockQuote(arena.alloc(BlockQuote {
                children: nodes,
                ..Default::default()
            })),
        ];
        Document {
            children: arena.nodes(&mut nodes),
            ..Default::default()
        }
    }

    #[test]
    fn an_expansion_takes_none_of_the_stack() {
        let run = || {
            let arena = Arena::new();
            let mut doc = chain(&arena);
            let mut findings = Vec::new();
            let settings = Settings {
                roundtrip: false,
                source_len: 0,
                tree: TreeKind::Supplied,
                origins: false,
                paths: PathMode::Keep,
            };
            let guard = expand(&mut doc, &arena, settings, &mut findings);
            let mut nodes = doc
                .children
                .last()
                .and_then(Node::children)
                .unwrap_or_default();
            let mut levels = 0;
            while let [inner, Node::Text(spelled)] = nodes {
                assert_eq!(spelled.value, "{{ $gone }}");
                levels += 1;
                nodes = match inner {
                    Node::BlockExtension(e) => e.fallback,
                    _ => inner.children().unwrap_or_default(),
                };
            }
            assert!(matches!(nodes, [Node::Text(t)] if t.value == "X"));
            let in_file = findings
                .iter()
                .filter(|f| f.file.as_deref() == Some("f.crv"))
                .count();
            (guard.is_some(), levels, findings.len(), in_file)
        };
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert_eq!(
            thread.ok().and_then(|t| t.join().ok()),
            Some((true, LEVELS, LEVELS, LEVELS - 100))
        );
    }
}
