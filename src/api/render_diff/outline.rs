//! Containers for their own tags: their blocks are compared on their own, and rendering all of them at every level
//! around them would take the cube of the depth, which included files carry past the depth of one file.

use super::fragment_context::holding;
use super::includes::included_blocks;
use super::items::is_task;
use super::{Diff, Error, Source, Value, children, kind};
use serde_json::json;

/// The levels of containers below which a changed block is replaced whole. One file never nests as deep.
const DEEPEST: usize = 400;

/// The levels below which a container is no longer rendered whole to find it unchanged: its parts find that too.
pub(super) const SHALLOW: usize = 16;

/// Whether a changed block of this kind is marked in the blocks it holds.
fn is_container(kind: &str) -> bool {
    matches!(kind, "block_quote" | "list" | "definition_list")
}

/// `block` for the lines it stands on: a container without a caption stands on its own, whatever it holds.
fn trimmed(block: &Value) -> Value {
    match included_blocks(block) {
        Some(blocks) => holding(block, blocks.iter().map(trimmed).collect()),
        None if is_container(kind(block)) && block.get("caption").is_none() => {
            holding(block, Vec::new())
        }
        None => block.clone(),
    }
}

/// `blocks` with the text that the label of a task reads, without the layout of quotes and lists.
fn flattened(blocks: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for block in blocks {
        match kind(block) {
            "include" if included_blocks(block).is_some() => {
                out.push(holding(block, flattened(children(block))));
            }
            "block_quote" | "list" if block.get("caption").is_none() => {
                out.extend(flattened(children(block)));
            }
            "list_item" => out.extend(flattened(children(block))),
            _ => out.push(block.clone()),
        }
    }
    out
}

impl Diff<'_> {
    /// `node` for its tags and the line its first block opens.
    pub(super) fn outline(&self, node: &Value) -> Value {
        let parts = children(node);
        let outlined = match kind(node) {
            "list" | "definition_list" => {
                let empty = parts.iter().map(|part| holding(part, Vec::new()));
                empty.collect()
            }
            "list_item" if is_task(node) => {
                if !self.is_deep(node) {
                    return node.clone();
                }
                // The text of its own paragraphs is the whole label. A quote keeps other text out of these.
                let own = parts.iter().map(|part| match kind(part) {
                    "block_quote" | "list" if part.get("caption").is_none() => {
                        json!({"type": "block_quote", "children": flattened(children(part))})
                    }
                    _ => part.clone(),
                });
                own.collect()
            }
            "block_quote" | "list_item" | "definition_description" => {
                parts.iter().map(trimmed).collect()
            }
            _ => return node.clone(),
        };
        holding(node, outlined)
    }

    /// The HTML of the live `node` with the tags that its compared blocks are put into.
    pub(super) fn outlined(&self, node: &Value) -> Result<String, Error> {
        self.fragment_of(Source::Next, node, self.outline(node))
    }

    /// Whether a changed block of this kind is replaced whole.
    pub(super) fn is_deepest(&self, kind: &str) -> bool {
        is_container(kind) && self.nested.get() >= DEEPEST
    }

    /// Whether the blocks in `node` are compared without a render of all of them.
    pub(super) fn is_deep(&self, node: &Value) -> bool {
        let has_parts = is_container(kind(node))
            || matches!(kind(node), "list_item" | "definition_description");
        has_parts && self.nested.get() >= SHALLOW && !self.is_deepest(kind(node))
    }
}
