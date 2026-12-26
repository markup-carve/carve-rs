//! Structural tree comparison for the writer's equivalence and loss checks.

use super::{Value, children, has, result_fields, results, s, skipped_in, text};
use crate::ast::NodeKind;
use crate::view::{Arr, JsonTree, V};
use crate::write::inline::{empty_wrapper, invisible_text};
use crate::write::node::kind;

/// The compared fields of a node held on the stack; a node with more spills to a vector.
const FIELDS: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comparison {
    Tree,
    Unmarked,
    Written { unmarked: bool },
}

/// The compared fields of one node, in key order.
struct Compared<'t> {
    inline: [(&'t str, V<'t>); FIELDS],
    len: usize,
    spill: Vec<(&'t str, V<'t>)>,
}

impl<'t> Compared<'t> {
    fn of(node: V<'t>, span_marks: bool) -> Self {
        let mut out = Self {
            inline: [("", V::Null); FIELDS],
            len: 0,
            spill: Vec::new(),
        };
        let fields = result_fields(node);
        node.each(&mut |k, v| {
            if skipped_in(node, fields, k, span_marks) {
                return;
            }
            if let Some(slot) = out.inline.get_mut(out.len) {
                *slot = (k, v);
            } else {
                out.spill.push((k, v));
            }
            out.len += 1;
        });
        out
    }

    fn get(&self, at: usize) -> Option<&(&'t str, V<'t>)> {
        self.inline
            .get(..self.len.min(FIELDS))
            .and_then(|i| i.get(at))
            .or_else(|| self.spill.get(at.checked_sub(FIELDS)?))
    }
}

/// Whether two neighbors of `items` are text nodes, which C2-A-161 compares joined.
fn has_adjacent_text(items: Arr<'_>) -> bool {
    fn adjacent<J: JsonTree>(values: &[J]) -> bool {
        let is_text = |v: &J| v.field("type").and_then(J::string) == Some("text");
        values
            .windows(2)
            .any(|w| matches!(w, [x, y] if is_text(x) && is_text(y)))
    }
    match items {
        Arr::Json(values) => return adjacent(values),
        Arr::Imp(values) => return adjacent(values),
        _ => {}
    }
    let mut last_text = false;
    for item in items {
        let is_text = kind(item) == NodeKind::Text;
        if is_text && last_text {
            return true;
        }
        last_text = is_text;
    }
    false
}

/// A node of a compared array: a text node can stand for neighbors joined, with their joined value.
#[derive(Clone)]
struct Item<'t> {
    node: V<'t>,
    joined: Option<String>,
}

/// Two text nodes whose other fields agree; only such runs join, so a field that differs is compared.
pub(in crate::write) fn joinable_texts(last: V<'_>, next: V<'_>) -> bool {
    if kind(last) != NodeKind::Text || kind(next) != NodeKind::Text {
        return false;
    }
    let run = |k: &str| matches!(k, "type" | "value" | "pos" | "segments");
    let (mut own, mut other, mut same) = (0, 0, true);
    last.each(&mut |k, p| {
        if !run(k) {
            own += 1;
            same = same
                && next
                    .get(k)
                    .is_some_and(|q| equal_values(p, q, false, Comparison::Tree));
        }
    });
    next.each(&mut |k, _| other += usize::from(!run(k)));
    same && own == other
}

fn coalesced(items: Arr<'_>, mode: Comparison) -> Vec<Item<'_>> {
    let mut out = Vec::with_capacity(items.len());
    append_items(&mut out, items, mode, false);
    out
}

// C2-A-175: a small caps wrapper writes its children. The wrapper loss
// was recorded during emission, so verify their joined spelling here.
fn append_items<'a>(
    out: &mut Vec<Item<'a>>,
    items: Arr<'a>,
    mode: Comparison,
    inside_wrapper: bool,
) {
    for item in items {
        if matches!(mode, Comparison::Written { .. }) {
            if kind(item) == NodeKind::SmallCaps {
                append_items(out, children(item), mode, true);
                continue;
            }
            // C2-W-116: a pair without content is written as nothing.
            if empty_wrapper(item) {
                continue;
            }
        }
        if inside_wrapper && invisible_text(item) {
            continue;
        }
        if let Some(last) = out.last_mut()
            && joinable_texts(last.node, item)
        {
            let mut joined = last
                .joined
                .take()
                .unwrap_or_else(|| text(last.node).to_string());
            joined.push_str(text(item));
            last.joined = Some(joined);
            continue;
        }
        out.push(Item {
            node: item,
            joined: None,
        });
    }
}

pub fn list_has_span_marks(table: V<'_>) -> bool {
    children(table).iter().any(|g| {
        children(g).iter().any(|r| {
            children(r)
                .iter()
                .any(|c| kind(c) == NodeKind::TableCell && has(c, "span"))
        })
    })
}

/// The span-mark flag below a node: a table reads it off its cells. The unmarked mode applies where no cell of the JSON
/// side has a span mark.
fn inner_marks(a: V<'_>, b: V<'_>, table: bool, span_marks: bool, mode: Comparison) -> bool {
    if !table {
        return span_marks;
    }
    list_has_span_marks(b)
        || (!(matches!(
            mode,
            Comparison::Unmarked | Comparison::Written { unmarked: true }
        ) && matches!(a, V::Json(_) | V::Imp(_)))
            && list_has_span_marks(a))
}

pub fn equal_scalars(a: V<'_>, b: V<'_>) -> bool {
    if let (Some(x), Some(y)) = (a.as_str(), b.as_str()) {
        return x == y;
    }
    if a.is_number() && b.is_number() {
        return a.as_f64() == b.as_f64();
    }
    if let (Some(x), Some(y)) = (a.as_bool(), b.as_bool()) {
        return x == y;
    }
    a.is_null() && b.is_null()
}

fn equal_arrays(x: Arr<'_>, y: Arr<'_>, span_marks: bool, mode: Comparison) -> bool {
    let flattened = matches!(mode, Comparison::Written { .. })
        && x.iter()
            .any(|n| kind(n) == NodeKind::SmallCaps || empty_wrapper(n));
    if !flattened && !has_adjacent_text(x) && !has_adjacent_text(y) {
        return x.len() == y.len()
            && x.iter()
                .zip(y.iter())
                .all(|(l, r)| equal_values(l, r, span_marks, mode));
    }
    let (x, y) = (coalesced(x, mode), coalesced(y, Comparison::Tree));
    x.len() == y.len()
        && x.iter().zip(&y).all(|(l, r)| {
            equal_objects(
                l.node,
                l.joined.as_deref(),
                r.node,
                r.joined.as_deref(),
                span_marks,
                mode,
            )
        })
}

/// Two objects, where `lv` and `rv` replace the `value` field of a joined text node.
/// The `value` of a joined text node stands in for its own (C2-A-161).
fn equal_field(
    k: &str,
    p: V<'_>,
    q: V<'_>,
    joined: (Option<&str>, Option<&str>),
    span_marks: bool,
    mode: Comparison,
) -> bool {
    let (lv, rv) = joined;
    if k == "value" && (lv.is_some() || rv.is_some()) {
        let x = lv.or_else(|| p.as_str());
        return x.is_some() && x == rv.or_else(|| q.as_str());
    }
    equal_values(p, q, span_marks, mode)
}

/// [`equal_objects`] of two typed nodes, their fields zipped; `None` for two node types.
fn equal_nodes(
    a: V<'_>,
    b: V<'_>,
    joined: (Option<&str>, Option<&str>),
    inner: bool,
    mode: Comparison,
) -> Option<bool> {
    let (V::Node(x), V::Node(y)) = (a, b) else {
        return None;
    };
    let fields = result_fields(a);
    if fields.is_some_and(Vec::is_empty) {
        return equal_plain_nodes(x, y, joined, inner, mode);
    }
    let mut same = true;
    let zipped = x.view_zip(y, &mut |k, p, q| {
        if !same {
            return;
        }
        let p = p.filter(|_| !skipped_in(a, fields, k, inner));
        let q = q.filter(|_| !skipped_in(b, fields, k, inner));
        same = match (p, q) {
            (None, None) => true,
            (Some(p), Some(q)) => equal_field(k, p, q, joined, inner, mode),
            _ => false,
        };
    });
    zipped.then_some(same)
}

/// A node kind without derived result fields still omits source positions, but
/// needs no per-field lookup in the result schema during a read-back comparison.
fn equal_plain_nodes<'a, 'b>(
    x: &'a crate::ast::Node<'a>,
    y: &'b crate::ast::Node<'b>,
    joined: (Option<&str>, Option<&str>),
    inner: bool,
    mode: Comparison,
) -> Option<bool> {
    let mut same = true;
    let zipped = x.view_zip(y, &mut |k, p, q| {
        if !same || matches!(k, "pos" | "segments" | "srcByteLength") {
            return;
        }
        same = match (p, q) {
            (None, None) => true,
            (Some(p), Some(q)) => equal_field(k, p, q, joined, inner, mode),
            _ => false,
        };
    });
    zipped.then_some(same)
}

/// [`equal_objects`] of a JSON node and a typed node of the same type, the two
/// sorted field lists walked side by side; `None` for any other pair.
fn equal_json_node(
    a: V<'_>,
    b: V<'_>,
    joined: (Option<&str>, Option<&str>),
    span_marks: bool,
    mode: Comparison,
) -> Option<bool> {
    match (a, b) {
        (V::Json(value), V::Node(node)) => {
            equal_tree_node(value, node, b, joined, (span_marks, mode))
        }
        (V::Imp(value), V::Node(node)) => {
            equal_tree_node(value, node, b, joined, (span_marks, mode))
        }
        _ => None,
    }
}

/// [`equal_json_node`] of the JSON value `value`.
fn equal_tree_node<'n, J: JsonTree>(
    value: &J,
    node: &'n crate::ast::Node<'n>,
    b: V<'_>,
    joined: (Option<&str>, Option<&str>),
    (span_marks, mode): (bool, Comparison),
) -> Option<bool> {
    let map = value.entries()?;
    let a = value.view();
    let name = node.type_name();
    if value.field("type").and_then(J::string) != Some(name) {
        return None;
    }
    let inner = inner_marks(a, b, name == "table", span_marks, mode);
    let fields = results(node.kind());
    let mut left = map.filter(|(k, _)| !skipped_in(a, fields, k, inner));
    let mut same = true;
    node.view_each(&mut |kr, q| {
        if !same || skipped_in(b, fields, kr, inner) {
            return;
        }
        same = match left.next() {
            Some((kl, p)) => kl == kr && equal_field(kl, p.view(), q, joined, inner, mode),
            None => false,
        };
    });
    Some((same && left.next().is_none()) || unset_alt_equal(a, b))
}

fn equal_objects(
    a: V<'_>,
    lv: Option<&str>,
    b: V<'_>,
    rv: Option<&str>,
    span_marks: bool,
    mode: Comparison,
) -> bool {
    equal_fields_of(a, lv, b, rv, span_marks, mode) || unset_alt_equal(a, b)
}

/// Whether two images differ in the `alt`, and whether in the `src`, only as an unset field differs from an empty one.
fn unset_fields(a: V<'_>, b: V<'_>) -> (bool, bool) {
    if kind(a) != NodeKind::Image || kind(b) != NodeKind::Image {
        return (false, false);
    }
    let unset =
        |x: V<'_>, y: V<'_>| !has(x, "alt") && s(y, "alt") == Some("") && !has(y, "decorative");
    let no_src = |x: V<'_>, y: V<'_>| !has(x, "src") && !has(x, "key") && s(y, "src") == Some("");
    (unset(a, b) || unset(b, a), no_src(a, b) || no_src(b, a))
}

/// Whether the field `name` of two images differs without a loss (C2-W-011).
pub fn is_unset_field(a: V<'_>, b: V<'_>, name: &str) -> bool {
    match name {
        "alt" | "decorative" => unset_fields(a, b).0,
        "src" => unset_fields(a, b).1,
        _ => false,
    }
}

/// C2-W-011: an image with no `alt`, decorative or unknown, is written `![](URL)` and reads back with the empty
/// alt, and one with neither `src` nor `key` is written `![alt]()` and reads back with the empty `src`; the two are
/// the same image but for those fields.
fn unset_alt_equal(a: V<'_>, b: V<'_>) -> bool {
    let (alt, src) = unset_fields(a, b);
    if !(alt || src) {
        return false;
    }
    let bare = |x: V<'_>| {
        let mut v = x.to_value();
        if let Value::Object(m) = &mut v {
            if alt {
                m.remove("alt");
                m.remove("decorative");
            }
            if src {
                m.remove("src");
            }
        }
        v
    };
    let (x, y) = (bare(a), bare(b));
    equal_fields_of(
        V::Json(&x),
        None,
        V::Json(&y),
        None,
        false,
        Comparison::Tree,
    )
}

fn equal_fields_of(
    a: V<'_>,
    lv: Option<&str>,
    b: V<'_>,
    rv: Option<&str>,
    span_marks: bool,
    mode: Comparison,
) -> bool {
    if !(a.is_object() && b.is_object()) {
        return lv.is_none() && rv.is_none() && equal_values(a, b, span_marks, mode);
    }
    if let (V::Json(_) | V::Imp(_), V::Node(_)) = (a, b)
        && let Some(same) = equal_json_node(a, b, (lv, rv), span_marks, mode)
    {
        return same;
    }
    let inner = inner_marks(a, b, kind(a) == NodeKind::Table, span_marks, mode);
    if let Some(same) = equal_nodes(a, b, (lv, rv), inner, mode) {
        return same;
    }
    let l = Compared::of(a, inner);
    let fields = result_fields(b);
    let mut at = 0;
    let mut same = true;
    b.each(&mut |kr, q| {
        if !same || skipped_in(b, fields, kr, inner) {
            return;
        }
        let Some(&(kl, p)) = l.get(at) else {
            same = false;
            return;
        };
        at += 1;
        same = kl == kr && equal_field(kl, p, q, (lv, rv), inner, mode);
    });
    same && at == l.len
}

/// The typed pairs a parsed tree is made of, sent where [`equal_values`] dispatches them; `None` for any other pair.
fn equal_typed(a: V<'_>, b: V<'_>, span_marks: bool, mode: Comparison) -> Option<bool> {
    Some(match (a, b) {
        (V::Node(_), V::Node(_)) => equal_objects(a, None, b, None, span_marks, mode),
        (V::Nodes(x), V::Nodes(y)) => equal_arrays(Arr::Nodes(x), Arr::Nodes(y), span_marks, mode),
        (V::Str(x), V::Str(y)) => x == y,
        (V::Bool(x), V::Bool(y)) => x == y,
        _ => return None,
    })
}

fn equal_values(a: V<'_>, b: V<'_>, span_marks: bool, mode: Comparison) -> bool {
    if let Some(same) = equal_typed(a, b, span_marks, mode) {
        return same;
    }
    // The JSON side of an imported tree, read without the view's dispatch.
    let json = match a {
        V::Json(p) => equal_tree_value(p, b, span_marks, mode),
        V::Imp(p) => equal_tree_value(p, b, span_marks, mode),
        _ => None,
    };
    if let Some(same) = json {
        return same;
    }
    match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => return equal_arrays(x, y, span_marks, mode),
        (Some(_), None) | (None, Some(_)) => return false,
        (None, None) => {}
    }
    if a.is_object() || b.is_object() {
        return a.is_object() && b.is_object() && equal_objects(a, None, b, None, span_marks, mode);
    }
    equal_scalars(a, b)
}

/// [`equal_values`] of the JSON value `p` where its kind decides the comparison.
fn equal_tree_value<J: JsonTree>(
    p: &J,
    b: V<'_>,
    span_marks: bool,
    mode: Comparison,
) -> Option<bool> {
    if let Some(x) = p.string() {
        return Some(b.as_str() == Some(x));
    }
    if let Some(x) = p.boolean() {
        return Some(b.as_bool() == Some(x));
    }
    if let Some(x) = p.items() {
        return Some(
            b.as_array()
                .is_some_and(|y| equal_arrays(J::arr(x), y, span_marks, mode)),
        );
    }
    if p.entries().is_some() && matches!(b, V::Node(_)) {
        return equal_json_node(p.view(), b, (None, None), span_marks, mode);
    }
    None
}

/// C2-A-161 on two node lists, as the children of two paragraphs compare.
pub fn lists_equal(a: Arr<'_>, b: Arr<'_>) -> bool {
    equal_arrays(a, b, false, Comparison::Tree)
}

/// [`lists_equal`] as [`written_equal`] compares two trees.
pub(in crate::write) fn written_lists_equal(a: Arr<'_>, b: Arr<'_>, unmarked: bool) -> bool {
    equal_arrays(a, b, false, Comparison::Written { unmarked })
}

/// C2-A-161: whether two trees are the same document.
pub fn trees_equal<'a, 'b>(a: impl Into<V<'a>>, b: impl Into<V<'b>>) -> bool {
    equal_values(a.into(), b.into(), false, Comparison::Tree)
}

/// [`trees_equal`] where no table cell of the JSON side of `a` holds a span mark.
pub fn unmarked_trees_equal<'a, 'b>(a: impl Into<V<'a>>, b: impl Into<V<'b>>) -> bool {
    equal_values(a.into(), b.into(), false, Comparison::Unmarked)
}

/// Stage B verification after the loss of small caps or an empty pair, without weakening tree equivalence.
pub(in crate::write) fn written_equal(expected: V<'_>, parsed: V<'_>, unmarked: bool) -> bool {
    equal_values(expected, parsed, false, Comparison::Written { unmarked })
}
