//! The canonical spelling capability used by renderers without owning the writer.

use crate::ast::Node;

/// The writer's spelling and its losses for a template of document blocks.
pub(crate) struct CanonicalSpelling {
    pub source: String,
    pub losses: Vec<SpellingLoss>,
}

/// The writer's explanation and pointer into the temporary document.
pub(crate) struct SpellingLoss {
    pub code: &'static str,
    pub message: String,
    pub path: Option<String>,
}

/// A canonical-spelling capability supplied by the library composition root.
pub(crate) trait CanonicalSpeller {
    fn template_blocks(&self, nodes: &[&Node<'_>]) -> CanonicalSpelling;
}
