//! The two walks that number the nodes of a render view, over the arena tree and over its JSON. Both must visit the
//! same nodes in the same order. They keep what is open in a list and not on the stack: a chain of includes nests past
//! the depth of one file (C2-A-171), and the host sizes the stack on WASM.

use super::{RenderNodeIndex, slot_rows};
use crate::view::V;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The slot rows of a node type, in walk order.
fn rows_of(ty: Option<&str>) -> &'static [String] {
    static ROWS: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        let nodes = slot_rows().get("nodes").cloned().unwrap_or_default();
        serde_json::from_value(nodes).unwrap_or_default()
    });
    ty.and_then(|ty| rows.get(ty)).map_or(&[], Vec::as_slice)
}

/// Opens the values pushed from `at` on in their own order.
fn in_order<T>(open: &mut [T], at: usize) {
    if let Some(added) = open.get_mut(at..) {
        added.reverse();
    }
}

/// What is open around the walk of the arena tree, innermost last.
enum Open<'v> {
    Node(V<'v>),
    /// A value and the row that leads on from it; an empty row ends at nodes.
    Slot(V<'v>, &'static str),
    /// The children of a list from this index on.
    Items(V<'v>, usize),
}

pub(super) fn walk_view<E>(
    root: V<'_>,
    mut visit: impl FnMut(V<'_>, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    let mut next = 0;
    let mut open = vec![Open::Node(root)];
    while let Some(item) = open.pop() {
        match item {
            Open::Node(node) => {
                visit(node, RenderNodeIndex(next))?;
                next += 1;
                let rows = rows_of(node.ty().as_str()).iter().rev();
                open.extend(rows.map(|row| Open::Slot(node, row)));
            }
            Open::Slot(value, "") => {
                if value.as_array().is_some() {
                    open.push(Open::Items(value, 0));
                } else if value.ty().as_str().is_some() {
                    open.push(Open::Node(value));
                }
            }
            Open::Slot(value, row) => {
                let (head, tail) = row.split_once('.').unwrap_or((row, ""));
                if head == "*" {
                    let at = open.len();
                    value.each(&mut |_, child| open.push(Open::Slot(child, tail)));
                    in_order(&mut open, at);
                } else {
                    open.extend(value.get(head).map(|child| Open::Slot(child, tail)));
                }
            }
            Open::Items(list, at) => {
                if let Some(child) = list.as_array().and_then(|items| items.get(at)) {
                    open.push(Open::Items(list, at + 1));
                    if child.ty().as_str().is_some() {
                        open.push(Open::Node(child));
                    }
                }
            }
        }
    }
    Ok(())
}

/// What is open around the walk of the JSON, innermost last.
enum OpenMut<'v> {
    Node(&'v mut Value),
    Slots(&'v mut Value, Rows),
    Items(std::slice::IterMut<'v, Value>),
}

/// Rows that share the fields read so far, which end before the byte `from`.
#[derive(Clone, Copy)]
struct Rows {
    rows: &'static [String],
    from: usize,
}

impl Rows {
    fn tail(self, row: &'static str) -> &'static str {
        row.get(self.from..).unwrap_or("")
    }

    fn heads(self) -> impl Iterator<Item = &'static str> {
        self.rows
            .iter()
            .map(move |row| self.tail(row).split('.').next().unwrap_or(""))
    }

    /// Whether the fields read so far lead to nodes.
    fn at_nodes(self) -> bool {
        self.rows
            .first()
            .is_some_and(|row| self.tail(row).is_empty())
    }

    /// The rows that go on with the field, and the place of the first. The rows of one field stand together.
    fn under(self, field: &str) -> Option<(usize, Self)> {
        let first = self.heads().position(|head| head == field)?;
        let count = self
            .heads()
            .skip(first)
            .take_while(|head| *head == field)
            .count();
        let rows = self.rows.get(first..first + count)?;
        Some((
            first,
            Self {
                rows,
                from: self.from + field.len() + 1,
            },
        ))
    }
}

pub(super) fn walk_json<E>(
    root: &mut Value,
    mut visit: impl FnMut(&mut Value, RenderNodeIndex) -> Result<(), E>,
) -> Result<(), E> {
    let mut next = 0;
    let mut open = vec![OpenMut::Node(root)];
    while let Some(last) = open.last_mut() {
        if let OpenMut::Items(items) = last {
            match items.next() {
                Some(child) if child.get("type").is_some() => open.push(OpenMut::Node(child)),
                Some(_) => {}
                None => {
                    open.pop();
                }
            }
            continue;
        }
        match open.pop() {
            Some(OpenMut::Node(node)) => {
                visit(node, RenderNodeIndex(next))?;
                next += 1;
                let rows = rows_of(node.get("type").and_then(Value::as_str));
                open_fields(node, Rows { rows, from: 0 }, &mut open);
            }
            Some(OpenMut::Slots(value, rows)) if !rows.at_nodes() => {
                open_fields(value, rows, &mut open);
            }
            Some(OpenMut::Slots(Value::Array(items), _)) => {
                open.push(OpenMut::Items(items.iter_mut()));
            }
            Some(OpenMut::Slots(value, _)) if value.get("type").is_some() => {
                open.push(OpenMut::Node(value));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Opens the fields of an object that the rows go on with, in the order of the rows.
fn open_fields<'v>(value: &'v mut Value, rows: Rows, open: &mut Vec<OpenMut<'v>>) {
    let Some(fields) = value.as_object_mut() else {
        return;
    };
    let at = open.len();
    if let Some((_, rows)) = rows.under("*") {
        open.extend(fields.values_mut().map(|child| OpenMut::Slots(child, rows)));
    } else {
        let mut found: Vec<_> = fields
            .iter_mut()
            .filter_map(|(name, child)| rows.under(name).map(|(place, rows)| (place, child, rows)))
            .collect();
        found.sort_unstable_by_key(|(place, ..)| *place);
        open.extend(
            found
                .into_iter()
                .map(|(_, child, rows)| OpenMut::Slots(child, rows)),
        );
    }
    in_order(open, at);
}

#[cfg(test)]
mod tests {
    use super::{Rows, rows_of, slot_rows, walk_json, walk_view};
    use crate::Arena;
    use crate::ast::{BlockQuote, Document, Node};
    use crate::view::V;
    use serde_json::{Value, json};
    use std::convert::Infallible;

    fn text(value: &str) -> Value {
        json!({ "type": "text", "value": value })
    }

    /// The type and the value of each node in both walks.
    fn numbered(mut tree: Value) -> (Vec<String>, Vec<String>) {
        let mut view = Vec::new();
        let Ok(()) = walk_view(V::Json(&tree), |node, index| {
            assert_eq!(index.0, view.len());
            view.push(
                node.get("value")
                    .and_then(V::as_str)
                    .or(node.ty().as_str())
                    .unwrap_or("")
                    .to_string(),
            );
            Ok::<(), Infallible>(())
        });
        let mut json = Vec::new();
        let Ok(()) = walk_json(&mut tree, |node, index| {
            assert_eq!(index.0, json.len());
            let name = node
                .get("value")
                .or(node.get("type"))
                .and_then(Value::as_str);
            json.push(name.unwrap_or("").to_string());
            if let Some(fields) = node.as_object_mut() {
                fields.insert("origin".into(), Value::Null);
            }
            Ok::<(), Infallible>(())
        });
        (view, json)
    }

    #[test]
    fn both_walks_number_the_nodes_alike() {
        let tree = json!({ "type": "document",
            "metadata": {
                "footers": { "b": { "children": [text("f")] } },
                "bibliography": { "containerTitle": [text("c")], "title": [text("t2")] },
                "title": [text("t1"), "no node"],
                "headers": { "z": { "children": [text("h2")] }, "a": { "children": [text("h1")] } }
            },
            "children": [
                { "type": "block_extension", "name": "x", "slots": { "b": [text("s2")], "a": [text("s1")] },
                  "children": [text("k")], "fallback": [text("l")] },
                { "type": "table", "children": [], "caption": { "type": "caption", "children": [text("cap")] } }
            ]
        });
        let (view, json) = numbered(tree);
        assert_eq!(view, json);
        let at = |name: &str| view.iter().position(|n| n == name);
        for name in [
            "f", "c", "t2", "t1", "h1", "h2", "s1", "s2", "k", "l", "cap",
        ] {
            assert!(at(name).is_some(), "{name} in {view:?}");
        }
        assert!(
            at("t1") < at("t2") && at("t2") < at("c") && at("h1") < at("h2") && at("s1") < at("s2")
        );
    }

    /// `Rows::under` opens each field once, with all its rows.
    #[test]
    fn the_rows_of_one_field_stand_together() {
        for (ty, rows) in slot_rows()["nodes"].as_object().into_iter().flatten() {
            assert_eq!(
                Some(rows_of(Some(ty)).len()),
                rows.as_array().map(Vec::len),
                "{ty}"
            );
            let mut open = vec![Rows {
                rows: rows_of(Some(ty)),
                from: 0,
            }];
            while let Some(rows) = open.pop() {
                let mut heads: Vec<_> = rows.heads().collect();
                heads.dedup();
                let under: Vec<_> = heads.iter().filter_map(|head| rows.under(head)).collect();
                assert_eq!(
                    under.iter().map(|(_, rows)| rows.rows.len()).sum::<usize>(),
                    rows.rows.len(),
                    "{ty}"
                );
                assert!(!heads.contains(&"*") || heads.len() == 1, "{ty}");
                open.extend(
                    under
                        .into_iter()
                        .map(|(_, rows)| rows)
                        .filter(|rows| !rows.at_nodes()),
                );
            }
        }
    }

    #[test]
    fn the_walks_take_none_of_the_stack() {
        const LEVELS: usize = 10_000;
        let run = || {
            let arena = Arena::new();
            let mut doc = Document::default();
            let mut json = json!([]);
            for _ in 0..LEVELS {
                let children = std::mem::take(&mut doc.children);
                doc.children = arena.one(Node::BlockQuote(arena.alloc(BlockQuote {
                    children,
                    ..Default::default()
                })));
                json = Value::Array(vec![Value::Object(serde_json::Map::from_iter([
                    ("type".to_string(), "block_quote".into()),
                    ("children".to_string(), json),
                ]))]);
            }
            let mut tree = Value::Object(serde_json::Map::from_iter([
                ("type".to_string(), "document".into()),
                ("children".to_string(), json),
            ]));
            let (mut view, mut found) = (0, 0);
            let Ok(()) = walk_view(V::Doc(&doc), |_, _| {
                view += 1;
                Ok::<(), Infallible>(())
            });
            let Ok(()) = walk_json(&mut tree, |_, _| {
                found += 1;
                Ok::<(), Infallible>(())
            });
            // A drop recurses once per level.
            std::mem::forget(tree);
            (view, found)
        };
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert_eq!(
            thread.ok().and_then(|t| t.join().ok()),
            Some((LEVELS + 1, LEVELS + 1))
        );
    }
}
