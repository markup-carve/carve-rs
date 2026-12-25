//! Common scalar and list reads from the writer's tree views.

use super::{lists, scalars};
use crate::view::{Arr, V};

#[inline]
pub fn list<'t>(n: impl Into<V<'t>>, field: &str) -> Option<Arr<'t>> {
    let n: V<'t> = n.into();
    match n {
        V::Doc(doc) if field == "children" => Some(Arr::Nodes(doc.children)),
        V::Node(node) => lists::get(node, field).or_else(|| n.get(field).and_then(V::as_array)),
        V::Imp(value) => value
            .as_object()?
            .get(field)?
            .as_array()
            .map(|items| Arr::Imp(items)),
        _ => n.get(field).and_then(V::as_array),
    }
}

#[inline]
pub fn s<'t>(n: impl Into<V<'t>>, field: &str) -> Option<&'t str> {
    let n: V<'t> = n.into();
    match n {
        V::Node(node) => scalars::text(node, field).or_else(|| n.get(field).and_then(V::as_str)),
        V::Marker(marker) => match field {
            "kind" => Some(marker.kind),
            "char" => marker.bullet,
            "style" => marker.style,
            "delimiter" => marker.delimiter,
            _ => None,
        },
        V::Task(task) if field == "mark" => Some(task.mark),
        V::Imp(value) => value.as_object()?.get(field)?.as_str(),
        _ => n.get(field).and_then(V::as_str),
    }
}

#[inline]
pub fn text<'t>(n: impl Into<V<'t>>) -> &'t str {
    let n: V<'t> = n.into();
    match n {
        V::Node(crate::ast::Node::Text(t)) => t.value,
        V::Imp(crate::shared_value::Value::Object(map)) => map
            .get_field(crate::shared_value::Field::Value)
            .and_then(crate::shared_value::Value::as_str)
            .unwrap_or(""),
        _ => s(n, "value").unwrap_or(""),
    }
}
