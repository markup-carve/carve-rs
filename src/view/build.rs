//! The JSON value of a view. Below the first levels the open ones wait in a list: the tree of a chain of includes nests
//! past the depth of one file (C2-A-171), which the stack of a WASM build does not hold.

use super::V;
use crate::ast::preorder::reverse_from;
use serde_json::{Map, Value, json};

/// An array or an object whose entries are being built.
struct Level<'a> {
    /// Its key in the level around it.
    key: &'a str,
    built: Value,
    /// Where its entries start in the list of entries to build.
    first: usize,
}

impl<'a> Level<'a> {
    /// Opens `value` and puts its entries on `entries`, the first one last.
    fn open(key: &'a str, value: V<'a>, entries: &mut Vec<(&'a str, V<'a>)>) -> Self {
        let first = entries.len();
        let built = if let Some(items) = value.as_array() {
            entries.extend(items.iter().rev().map(|item| ("", item)));
            json!([])
        } else {
            value.each(&mut |key, child| entries.push((key, child)));
            reverse_from(entries, first);
            Map::new().into()
        };
        Self { key, built, first }
    }

    fn put(&mut self, key: &str, value: Value) {
        if let Some(items) = self.built.as_array_mut() {
            items.push(value);
        } else if let Some(fields) = self.built.as_object_mut() {
            fields.insert(key.to_string(), value);
        }
    }
}

/// The levels that are built on the stack, which is cheaper than the list: most trees have no more.
pub(super) const LEVELS_ON_STACK: usize = 16;

/// The JSON value of `view`, built with at most `levels` stack frames.
pub(super) fn nested(view: V<'_>, levels: usize) -> Value {
    if let Some(value) = view.scalar_value() {
        return value;
    }
    let Some(levels) = levels.checked_sub(1) else {
        return listed(view);
    };
    if let Some(items) = view.as_array() {
        return items.iter().map(|item| nested(item, levels)).collect();
    }
    let mut fields = Map::new();
    view.each(&mut |key, child| {
        fields.insert(key.to_string(), nested(child, levels));
    });
    fields.into()
}

/// The JSON value of the array or object `root`, without a stack frame for a level.
fn listed(root: V<'_>) -> Value {
    let mut entries = Vec::new();
    let mut around: Vec<Level<'_>> = Vec::new();
    let mut level = Level::open("", root, &mut entries);
    loop {
        if entries.len() > level.first
            && let Some((key, value)) = entries.pop()
        {
            if let Some(value) = value.scalar_value() {
                level.put(key, value);
            } else {
                let inner = Level::open(key, value, &mut entries);
                around.push(std::mem::replace(&mut level, inner));
            }
            continue;
        }
        let Some(outer) = around.pop() else {
            return level.built;
        };
        let done = std::mem::replace(&mut level, outer);
        level.put(done.key, done.built);
    }
}

#[cfg(test)]
mod tests {
    use super::V;
    use crate::Arena;
    use crate::api::json_payload::drop_value_iteratively;
    use crate::ast::{BlockQuote, Node};
    use serde_json::Value;

    /// Ten times the levels of a chain of 16 files at the nesting limit, far too many for a stack frame each in 256 KB.
    const LEVELS: usize = 32_000;

    #[test]
    fn a_tree_of_any_depth_becomes_json_on_a_small_stack() {
        let run = || {
            let arena = Arena::new();
            let mut node = Node::BlockQuote(arena.alloc(BlockQuote::default()));
            for _ in 1..LEVELS {
                let quote = BlockQuote {
                    children: arena.one(node),
                    ..BlockQuote::default()
                };
                node = Node::BlockQuote(arena.alloc(quote));
            }
            let json = V::Node(&node).to_value();
            let mut levels = 0;
            let mut at = Some(&json);
            while let Some(quote) = at {
                assert_eq!(
                    quote.get("type").and_then(Value::as_str),
                    Some("block_quote")
                );
                levels += 1;
                at = quote.pointer("/children/0");
            }
            assert_eq!(levels, LEVELS);
            drop_value_iteratively(json);
        };
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert!(thread.is_ok_and(|thread| thread.join().is_ok()));
    }

    #[test]
    fn the_json_equals_what_serde_writes() {
        let source = "= T {#a .b k=v}\n\n- [x] one\n  1. two[^n] :e[x]\n\n|= h |\n| [c]{.d} |\n\n[^n]: note\n\n::: q \"t\"\n::x[]\n:::\n";
        let arena = Arena::new();
        let doc = crate::parse_resolved_in(source, &crate::RenderOptions::default(), &arena)
            .unwrap_or_default();
        let children = serde_json::to_value(&*doc.children).unwrap_or_default();
        assert_eq!(children.as_array().map(Vec::len), Some(5));
        assert_eq!(V::Nodes(doc.children).to_value(), children);
        assert_eq!(V::Json(&children).to_value(), children);
    }

    /// More levels than are built on the stack, so the list builds the rest.
    #[test]
    fn a_tree_below_the_levels_on_the_stack_equals_what_serde_writes() {
        let source = format!("{}[a]{{.b}} :e[x]\n", "> ".repeat(40));
        let arena = Arena::new();
        let doc = crate::parse_resolved_in(&source, &crate::RenderOptions::default(), &arena)
            .unwrap_or_default();
        let children = serde_json::to_value(&*doc.children).unwrap_or_default();
        assert!(children.pointer(&"/0/children".repeat(40)).is_some());
        assert_eq!(V::Nodes(doc.children).to_value(), children);
    }
}
