//! Structured writer fields with typed AST and JSON-boundary reads.

use super::{caption, lists, scalars};
use crate::ast::Node;
use crate::view::V;

pub fn has<'t>(n: impl Into<V<'t>>, field: &str) -> bool {
    let n: V<'t> = n.into();
    if let V::Node(node) = n {
        match field {
            "attrs" => return node.attrs().is_some(),
            "children" => return node.children().is_some(),
            "caption" => return caption(n).is_some(),
            "title" | "short" | "fallback" | "pairs" | "base" | "annotation"
            | "longDescription" => return lists::get(node, field).is_some(),
            "key" | "src" | "alt" | "role" | "label" | "tocTarget" | "groupLabel" | "align"
            | "valign" | "span" => return scalars::text(node, field).is_some(),
            "decorative" => return scalars::boolean(node, field).is_some(),
            "rowHeadColumns" => return scalars::integer(node, field).is_some(),
            "task" => return matches!(node, Node::ListItem(item) if item.task.is_some()),
            "slots" => {
                return match node {
                    Node::BlockExtension(item) => item.slots.is_some_and(|value| !value.is_null()),
                    Node::InlineExtension(item) => item.slots.is_some_and(|value| !value.is_null()),
                    _ => false,
                };
            }
            _ => {}
        }
    }
    n.get(field).is_some_and(|v| !v.is_null())
}

pub fn marker<'a>(node: impl Into<V<'a>>) -> Option<V<'a>> {
    let node = node.into();
    match node {
        V::Node(Node::List(list)) => Some(V::Marker(&list.marker)),
        _ => node.get("marker"),
    }
}

pub fn task<'a>(node: impl Into<V<'a>>) -> Option<V<'a>> {
    let node = node.into();
    match node {
        V::Node(Node::ListItem(item)) => item.task.as_ref().map(V::Task),
        _ => node.get("task"),
    }
}

pub fn marker_start(marker: V<'_>) -> Option<i64> {
    match marker {
        V::Marker(marker) => marker.start,
        _ => marker.get("start").and_then(V::as_i64),
    }
}

pub fn task_mark(task: V<'_>) -> Option<&str> {
    match task {
        V::Task(task) => Some(task.mark),
        _ => task.get("mark").and_then(V::as_str),
    }
}

pub fn width(node: V<'_>) -> Option<f64> {
    match node {
        V::Node(Node::TableColumn(column)) => column.width,
        _ => node.get("width").and_then(V::as_f64),
    }
}
