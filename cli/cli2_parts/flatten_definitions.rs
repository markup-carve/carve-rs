//! Where `carve flatten` writes the definitions of a file that is included in a container (C2-T-047).

use serde_json::{Value, json};

/// Moves each definition and metadata block that stands in a container to the top level, directly after the outermost
/// block around it and in document order. Takes the tree with its includes expanded.
///
/// No walk here recurses: a chain of includes nests past the depth of one file.
pub(super) fn move_to_top_level(tree: &mut Value) {
    let Some(blocks) = children(tree) else {
        return;
    };
    let mut moved_tree = Vec::with_capacity(blocks.len());
    // The next block is the last one.
    let mut pending: Vec<Value> = std::mem::take(blocks);
    pending.reverse();
    while let Some(mut block) = pending.pop() {
        let definitions = take_definitions(&mut block);
        moved_tree.push(block);
        // A moved footnote can hold an include with definitions of its own, which follow it directly.
        pending.extend(definitions.into_iter().rev());
    }
    *blocks = moved_tree;
}

/// Gives each item, description and footnote without a block the empty comment that an import gives it (C2-T-047). A
/// parsed body holds a block, so an include emptied these.
pub(super) fn fill_empty_bodies(tree: &mut Value) {
    let mut open = vec![tree];
    while let Some(node) = open.pop() {
        let is_empty = children(node).is_some_and(|blocks| blocks.is_empty());
        let comment = is_empty.then(|| empty_body_comment(node)).flatten();
        if let Some(blocks) = children(node) {
            blocks.extend(comment);
            open.extend(blocks);
        }
    }
}

/// The body of `- %%` and `: %%` (C2-M-116), or that of `[^a]: {%%}` (C2-M-063).
fn empty_body_comment(node: &Value) -> Option<Value> {
    match node.get("type").and_then(Value::as_str)? {
        "list_item" | "definition_description" => {
            Some(json!({ "type": "comment", "form": "line", "value": "" }))
        }
        "footnote" => Some(json!({
            "type": "paragraph",
            "children": [{ "type": "comment", "form": "braced", "value": "" }],
        })),
        _ => None,
    }
}

/// The definitions below `block` in document order, without those that stand in another definition.
fn take_definitions(block: &mut Value) -> Vec<Value> {
    let mut taken = Vec::new();
    let mut open: Vec<&mut Value> = children(block).into_iter().flatten().rev().collect();
    while let Some(node) = open.pop() {
        if stands_at_top_level(node) {
            taken.push(node.take());
        } else {
            open.extend(children(node).into_iter().flatten().rev());
        }
    }
    if !taken.is_empty() {
        drop_taken(block);
    }
    taken
}

/// Removes the nulls that [`take_definitions`] left in the lists of children, which hold nothing but nodes otherwise.
fn drop_taken(block: &mut Value) {
    let mut open = vec![block];
    while let Some(node) = open.pop() {
        if let Some(nodes) = children(node) {
            nodes.retain(|node| !node.is_null());
            open.extend(nodes);
        }
    }
}

fn children(node: &mut Value) -> Option<&mut Vec<Value>> {
    node.get_mut("children")?.as_array_mut()
}

/// Whether no container may hold the node (C2-A-049, C2-A-052, C2-A-220).
fn stands_at_top_level(node: &Value) -> bool {
    matches!(
        node.get("type").and_then(Value::as_str),
        Some(
            "footnote"
                | "link_reference_definition"
                | "abbreviation_def"
                | "citation_definition"
                | "snippet_definition"
                | "frontmatter"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::{Value, fill_empty_bodies, json, move_to_top_level};
    use crate::api::json_payload::drop_value_iteratively;

    #[test]
    fn a_deep_tree_takes_no_stack_per_level() {
        let run = || {
            let mut node = json!({ "type": "text" });
            for level in 0..32_000 {
                let kind = if level % 2 == 0 { "footnote" } else { "div" };
                let mut around = json!({ "type": kind });
                around["children"] = Value::Array(vec![node]);
                node = around;
            }
            let mut tree = json!({ "type": "document" });
            tree["children"] = Value::Array(vec![node]);
            move_to_top_level(&mut tree);
            fill_empty_bodies(&mut tree);
            let blocks = tree["children"].as_array().map(Vec::len);
            drop_value_iteratively(tree);
            assert_eq!(blocks, Some(16_001));
        };
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert!(thread.is_ok_and(|thread| thread.join().is_ok()));
    }
}
