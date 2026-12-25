//! Common node identity, kind and child access for the writer.

use super::list;
use crate::ast::NodeKind;
use crate::view::{Arr, V};

/// The identity of a node: its address, stable while the tree is borrowed.
pub fn id<'t>(n: impl Into<V<'t>>) -> usize {
    let n: V<'t> = n.into();
    n.addr()
}

#[inline]
pub fn ty<'t>(n: impl Into<V<'t>>) -> &'t str {
    let n: V<'t> = n.into();
    match n {
        V::Node(node) => node.type_name(),
        _ => n.get("type").and_then(V::as_str).unwrap_or(""),
    }
}

/// The kind of `n`: a parsed node's own, else the one its `type` names.
#[inline]
pub fn kind<'t>(n: impl Into<V<'t>>) -> NodeKind {
    let n: V<'t> = n.into();
    match n {
        V::Node(node) => node.kind(),
        V::Doc(_) => NodeKind::Document,
        V::Imp(crate::shared_value::Value::Object(map)) => map.kind(),
        V::Imp(_) => NodeKind::Unknown,
        _ => unknown_kind(n),
    }
}

#[cold]
fn unknown_kind(n: V<'_>) -> NodeKind {
    let name = match n {
        // Here and not in `kind`, which a call of itself keeps from being inlined.
        V::Frame(frame) => return kind(frame.node),
        V::Json(value) => crate::view::json_field(value, "type")
            .and_then(|field| field.as_str())
            .unwrap_or(""),
        _ => ty(n),
    };
    NodeKind::from_name(name)
}

/// Whether `a` and `b` have one type; two unknown types compare by name.
pub fn same_type<'t, 'u>(a: impl Into<V<'t>>, b: impl Into<V<'u>>) -> bool {
    let (a, b): (V<'t>, V<'u>) = (a.into(), b.into());
    let k = kind(a);
    k == kind(b) && (k != NodeKind::Unknown || ty(a) == ty(b))
}

pub fn is(n: Option<V<'_>>, k: NodeKind) -> bool {
    n.is_some_and(|n| kind(n) == k)
}

#[inline]
pub fn children<'t>(n: impl Into<V<'t>>) -> Arr<'t> {
    let n: V<'t> = n.into();
    match n {
        V::Doc(doc) => Arr::Nodes(&*doc.children),
        V::Node(node) => node.children().map_or_else(Arr::empty, Arr::Nodes),
        V::Imp(value) => value
            .as_object()
            .and_then(|map| map.get_field(crate::shared_value::Field::Children))
            .and_then(crate::shared_value::Value::as_array)
            .map_or_else(Arr::empty, |items| Arr::Imp(items)),
        _ => n
            .get("children")
            .and_then(V::as_array)
            .unwrap_or_else(Arr::empty),
    }
}

/// C2-A-175: the inline content of `n` in written order; a ruby gives each base, then its annotation.
pub fn written_inlines<'t>(n: impl Into<V<'t>>) -> Vec<V<'t>> {
    let n: V<'t> = n.into();
    if kind(n) != NodeKind::Ruby {
        return children(n).iter().collect();
    }
    let mut out = Vec::new();
    for pair in list(n, "pairs").unwrap_or_else(Arr::empty) {
        out.extend(list(pair, "base").unwrap_or_else(Arr::empty).iter());
        out.extend(list(pair, "annotation").unwrap_or_else(Arr::empty).iter());
    }
    out
}
