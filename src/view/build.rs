//! The JSON value of a view, built with its open levels in a list: the tree of a chain of includes nests past the
//! depth of one file (C2-A-171), which the stack of a WASM build does not hold.

use super::V;
use serde_json::{Map, Value};

/// An array or an object whose entries are being built. What needs no level of its own is in `built` from the start.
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
            let scalars: Option<Vec<_>> = items.iter().map(V::scalar_value).collect();
            scalars
                .unwrap_or_else(|| {
                    entries.extend(items.iter().rev().map(|item| ("", item)));
                    Vec::with_capacity(items.len())
                })
                .into()
        } else {
            let mut fields = Map::new();
            value.each(&mut |key, child| {
                if let Some(scalar) = child.scalar_value() {
                    fields.insert(key.to_string(), scalar);
                } else {
                    entries.push((key, child));
                }
            });
            fields.into()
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

/// The JSON value of the array or object `root`.
pub(super) fn value_of(root: V<'_>) -> Value {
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
}
