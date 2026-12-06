//! The canonical spelling capability used by renderers without owning the writer.

use crate::ast::Node;

/// The writer's spelling and its losses for a run of snippet definitions.
pub(crate) struct CanonicalSpelling {
    pub source: String,
    pub losses: Vec<&'static str>,
}

/// A canonical-spelling capability supplied by the library composition root.
pub(crate) trait CanonicalSpeller {
    fn snippets(&self, nodes: &[&Node<'_>]) -> CanonicalSpelling;
}
