//! Extension nodes in the expansion: the named slots in declared order (C2-X-020), and
//! the fallback, where a use gets core content (C2-X-022).

use super::scopes::FileScope;
use super::{Copy, Entry, Node, Pass, SlotMut, ast, copying, core_form, owned};
use crate::ast::ExtensionSlot;

/// The nodes of a copy with their count and their bytes (C2-N-094).
pub(super) struct Copied {
    pub(super) nodes: Vec<owned::Node>,
    pub(super) count: usize,
    pub(super) bytes: usize,
}

impl<'a> Pass<'a, '_> {
    /// The copy of the definition at `index`, in core form for a use in a fallback.
    pub(super) fn copy_of(&mut self, index: usize, core: bool) -> Option<&Copied> {
        if !core {
            return self.entries.get_mut(index)?.plain();
        }
        let entry = self.entries.get(index)?;
        if entry.core_copy.is_none() {
            self.make_core_copies(entry.include);
        }
        self.entries.get(index)?.core_copy.as_ref()
    }

    /// The core copies of every snippet of one file, so that its scope is built once.
    fn make_core_copies(&mut self, include: usize) {
        let indexes = self.scopes.take_entries(include);
        let scope = self.scopes.of(include);
        for index in indexes {
            if let Some(entry) = self.entries.get_mut(index) {
                entry.core_copy = entry.core(&scope);
            }
        }
    }

    pub(super) fn walk_block_extension(&mut self, e: &mut ast::BlockExtension<'a>) {
        let addr = std::ptr::from_ref(e).addr();
        self.walk_list(&mut e.children);
        self.walk_named_slots(e.name, e.slots.as_deref_mut());
        self.walk_fallback(&mut e.fallback);
        let metadata = SlotMut::Json(&mut e.metadata, "metadata");
        self.mirror_field(addr, metadata, "block_extension");
    }

    pub(super) fn walk_inline_extension(&mut self, e: &mut ast::InlineExtension<'a>) {
        let addr = std::ptr::from_ref(e).addr();
        self.walk_list(&mut e.children);
        self.walk_named_slots(e.name, e.slots.as_deref_mut());
        if let Some(fallback) = &mut e.fallback {
            self.walk_fallback(fallback);
        }
        let metadata = SlotMut::Json(&mut e.metadata, "metadata");
        self.mirror_field(addr, metadata, "inline_extension");
    }

    fn walk_named_slots(&mut self, name: &str, slots: Option<&mut [ExtensionSlot<'a>]>) {
        let Some(slots) = slots else { return };
        for name in self.declared.ordered(name, slots.iter().map(|s| s.name)) {
            if let Some(slot) = slots.iter_mut().find(|slot| slot.name == name) {
                self.walk_list(&mut slot.nodes);
            }
        }
    }

    #[allow(clippy::mut_mut)] // a list with a use is rebuilt into a new arena slice
    fn walk_fallback(&mut self, fallback: &mut &'a mut [Node<'a>]) {
        let outer = std::mem::replace(&mut self.core, true);
        self.walk_list(fallback);
        self.core = outer;
    }
}

impl Entry {
    fn plain(&mut self) -> Option<&Copied> {
        if self.copy.is_none() {
            let mut copy = Copy::default();
            let nodes = self
                .children
                .iter()
                .map(|child| copying::decode(copy.node(child)))
                .collect::<Option<_>>()?;
            self.copy = Some(Copied::new(nodes, &copy));
        }
        self.copy.as_ref()
    }

    fn core(&mut self, scope: &FileScope<'_>) -> Option<Copied> {
        let nodes = core_form::of(&self.plain()?.nodes, scope);
        let mut copy = Copy::default();
        for node in &nodes {
            copy.node(&owned::to_value(node).ok()?);
        }
        Some(Copied::new(nodes, &copy))
    }
}

impl Copied {
    fn new(nodes: Vec<owned::Node>, copy: &Copy) -> Self {
        Self {
            nodes,
            count: copy.count,
            bytes: copy.bytes,
        }
    }
}
