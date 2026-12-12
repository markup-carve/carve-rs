//! Canonical source spellings and readback of smart punctuation nodes.

use super::node::{self, N, s};
use crate::view::V;

pub(super) fn source(node: N<'_>) -> &str {
    match s(node, "kind") {
        Some("rightwards_arrow") => "-->",
        Some("leftwards_arrow") => "<--",
        Some("left_right_arrow") => "<-->",
        Some("rightwards_double_arrow") => "==>",
        Some("leftwards_double_arrow") => "<==",
        Some("left_right_double_arrow") => "<==>",
        _ => s(node, "source").unwrap_or(""),
    }
}

pub(super) fn is_arrow(node: N<'_>) -> bool {
    matches!(
        s(node, "kind"),
        Some(
            "rightwards_arrow"
                | "leftwards_arrow"
                | "left_right_arrow"
                | "rightwards_double_arrow"
                | "leftwards_double_arrow"
                | "left_right_double_arrow"
        )
    )
}

/// Canonical source may differ from authored source while kind and glyph stay fixed.
pub(super) fn same_after_canonicalizing(a: V<'_>, b: V<'_>) -> bool {
    has_arrow(a) && same_except_arrow_source(a, b)
}

fn has_arrow(value: V<'_>) -> bool {
    if is_arrow(value) {
        return true;
    }
    if let Some(items) = value.as_array() {
        return items.iter().any(has_arrow);
    }
    let mut found = false;
    value.each(&mut |_, child| {
        if !found {
            found = has_arrow(child);
        }
    });
    found
}

fn same_except_arrow_source(a: V<'_>, b: V<'_>) -> bool {
    if node::trees_equal(a, b) {
        return true;
    }
    if let (Some(left), Some(right)) = (a.as_array(), b.as_array()) {
        return left.len() == right.len()
            && left
                .iter()
                .zip(right.iter())
                .all(|(x, y)| same_except_arrow_source(x, y));
    }
    if !a.is_object() || !b.is_object() {
        return false;
    }
    let (mut equal, mut left_count, mut right_count) = (true, 0, 0);
    a.each(&mut |name, value| {
        if node::skipped_in(a, node::result_fields(a), name, false) {
            return;
        }
        left_count += 1;
        if name == "source" && is_arrow(a) && s(a, "kind") == s(b, "kind") {
            return;
        }
        equal &= b
            .get(name)
            .is_some_and(|other| same_except_arrow_source(value, other));
    });
    b.each(&mut |name, _| {
        right_count += usize::from(!node::skipped_in(b, node::result_fields(b), name, false));
    });
    equal && left_count == right_count
}
