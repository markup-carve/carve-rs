//! Containers for their own tags: their blocks are compared on their own, and rendering all of them at every level
//! around them would take the cube of the depth, which included files carry past the depth of one file.

use super::fragment_context::holding;
use super::includes::included_blocks;
use super::{Diff, Error, Source, Value, children, kind};

/// The levels of containers below which a changed block is replaced whole. One file never nests as deep.
const DEEPEST: usize = 400;

/// The levels below which a container is no longer rendered whole to find it unchanged: its parts find that too.
pub(super) const SHALLOW: usize = 16;

/// Whether a changed block of this kind is marked in the blocks it holds.
fn is_container(node: &Value) -> bool {
    matches!(kind(node), "block_quote" | "list" | "definition_list")
}

/// `block` for the lines it stands on: a container without a caption stands on its own, whatever it holds.
fn trimmed(block: &Value) -> Value {
    match included_blocks(block) {
        Some(blocks) => holding(block, blocks.iter().map(trimmed).collect()),
        None if is_container(block) && block.get("caption").is_none() => holding(block, Vec::new()),
        None => block.clone(),
    }
}

/// `node` for its tags and the line its first block opens.
pub(super) fn outline(node: &Value) -> Value {
    let parts = children(node).iter();
    match kind(node) {
        "list" | "definition_list" => {
            holding(node, parts.map(|part| holding(part, Vec::new())).collect())
        }
        // The label of a task reads all of its text.
        "list_item" if node.get("task").is_some_and(|task| !task.is_null()) => node.clone(),
        "block_quote" | "list_item" | "definition_description" => {
            holding(node, parts.map(trimmed).collect())
        }
        _ => node.clone(),
    }
}

impl Diff<'_> {
    /// The HTML of the live `node` with the tags that its compared blocks are put into.
    pub(super) fn outlined(&self, node: &Value) -> Result<String, Error> {
        self.fragment_of(Source::Next, node, outline(node))
    }

    /// Whether a changed `node` is replaced whole.
    pub(super) fn is_deepest(&self, node: &Value) -> bool {
        is_container(node) && self.nested.get() >= DEEPEST
    }

    /// Whether the blocks in `node` are compared without a render of all of them.
    pub(super) fn is_deep(&self, node: &Value) -> bool {
        let has_parts =
            is_container(node) || matches!(kind(node), "list_item" | "definition_description");
        has_parts && self.nested.get() >= SHALLOW && !self.is_deepest(node)
    }
}
