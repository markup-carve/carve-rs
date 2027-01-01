//! Each walk over the whole tree of a write takes none of the stack per level: the tree of a chain of includes nests
//! past the depth of one file.
use super::blocks::runs_below;
use super::*;
use crate::api::json_payload::drop_value_iteratively;
use crate::ast::{BlockQuote, Div, Node};
use serde_json::Map;

/// Ten times the levels of a chain of 16 files at the nesting limit.
const LEVELS: usize = 32_000;

fn on_a_small_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
    assert!(thread.is_ok_and(|thread| thread.join().is_ok()));
}

/// Quotes and divs in turn.
fn nested(arena: &Pool) -> Node<'_> {
    let mut node = Node::BlockQuote(arena.alloc(BlockQuote::default()));
    for level in 1..LEVELS {
        let children = arena.one(node);
        node = if level % 2 == 0 {
            Node::BlockQuote(arena.alloc(BlockQuote {
                children,
                ..BlockQuote::default()
            }))
        } else {
            Node::Div(arena.alloc(Div {
                children,
                ..Div::default()
            }))
        };
    }
    node
}

#[test]
fn the_walks_of_a_write_take_no_stack_per_level() {
    on_a_small_stack(|| {
        let arena = Pool::new();
        let tree = nested(&arena);
        let json = V::Node(&tree).to_value();
        for view in [V::Node(&tree), V::Json(&json)] {
            let mut below = Vec::new();
            node::descendants(view, &mut below);
            assert_eq!(below.len(), LEVELS - 1);
            assert!(!node::holds_standard_data(view, false));
            assert!(spans::add(view, Some(true)).is_none());
            let pool = Pool::new();
            let run = runs_below(&mut Writer::new(&pool, false), view);
            // The innermost div has a run of three, each of the others one colon more than the div in it.
            assert_eq!(run, LEVELS / 2 - 1 + 2);
        }
        let mut ids = Vec::new();
        repair::json_node_ids(&json, &mut ids);
        assert_eq!(ids.len(), LEVELS);
        // Each node is an object in the array of the node around it.
        assert_eq!(JsonFacts::of(&json).nodes("div"), Some(LEVELS / 2));
        assert!(!trim::has_trim_target(&json));
        let plain = node::without_standard_data(V::Node(&tree), false);
        let mut held = Map::new();
        held.insert("type".into(), "block_extension".into());
        held.insert("name".into(), "ex.a".into());
        held.insert("children".into(), Value::Array(vec![plain]));
        let held = Value::Object(held);
        let w = Writer::new(&arena, false);
        // The extension has no source form, so the walk goes on into what it holds.
        assert!(extension::with_core_sources(&w, V::Json(&held), V::Null).is_none());
        let without = node::without_atom_attributes(V::Node(&tree));
        for value in [json, held, without] {
            drop_value_iteratively(value);
        }
    });
}
