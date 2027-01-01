//! The copies of a definition: a use in the fallback of an extension gets core content (C2-X-022).

use super::{Copy, Pass, copying, core_form, owned};

/// The nodes of a copy with their count and their bytes (C2-N-094).
pub(super) struct Copied {
    pub(super) nodes: Vec<owned::Node>,
    pub(super) count: usize,
    pub(super) bytes: usize,
}

impl Pass<'_, '_> {
    /// The copy of the definition at `index`, in core form for a use in a fallback.
    pub(super) fn copy_of(&mut self, index: usize, core: bool) -> Option<&Copied> {
        let entry = self.entries.get_mut(index)?;
        if entry.copy.is_none() {
            let mut copy = Copy::default();
            let nodes = entry
                .children
                .iter()
                .map(|child| copying::decode(copy.node(child)))
                .collect::<Option<_>>()?;
            entry.copy = Some(Copied::new(nodes, &copy));
        }
        if !core {
            return entry.copy.as_ref();
        }
        if entry.core_copy.is_none() {
            let nodes = core_form::of(&entry.copy.as_ref()?.nodes, self.scopes.of(entry.include));
            let mut copy = Copy::default();
            for node in &nodes {
                copy.node(&owned::to_value(node).ok()?);
            }
            entry.core_copy = Some(Copied::new(nodes, &copy));
        }
        entry.core_copy.as_ref()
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
