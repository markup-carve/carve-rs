//! C2-H-215: the snippet carriers of a render under `roundtrip`.

use super::Renderer;
use crate::ast::Node;

impl Renderer<'_, '_> {
    /// The carriers of the expanded snippet use `n` stands for.
    #[inline]
    pub(super) fn snippet_tail(&self, n: &Node<'_>) -> Option<String> {
        self.snippets?;
        Self::snippet_tail_at(n.payload_addr())
    }

    /// [`Self::snippet_tail`] of a node's own struct.
    #[inline]
    pub(super) fn snippet_tail_of<T>(&self, payload: &T) -> Option<String> {
        self.snippets?;
        Self::snippet_tail_at(std::ptr::from_ref(payload).addr())
    }

    /// The `N` of the innermost expanded use around a copied note reference, link or extension.
    pub(super) fn snippet_mark(&self, n: &Node<'_>) -> Option<usize> {
        self.snippets?;
        crate::snippet::expand::with_side(|side| side?.marks.get(&n.payload_addr()).copied())
    }

    /// The use a note mark behind the open link names: none where the link is in the same use.
    pub(super) fn moved_note_mark(&self, n: &Node<'_>) -> Option<usize> {
        self.snippet_mark(n)
            .filter(|mark| self.snippets != Some(Some(*mark)))
            .or(self.slot_mark)
    }

    fn snippet_tail_at(addr: usize) -> Option<String> {
        crate::snippet::expand::with_side(|side| {
            let c = side?.carriers.get(&addr)?;
            let mode = if c.block { "block" } else { "inline" };
            let scope = if c.include {
                " data-carve-snippet-scope=\"include\""
            } else {
                ""
            };
            Some(format!(
                " data-carve-snippet=\"{}:{mode}:${}\"{scope}",
                c.n, c.name
            ))
        })
    }
}
