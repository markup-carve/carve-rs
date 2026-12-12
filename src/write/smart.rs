//! Canonical source spellings of smart punctuation nodes.

use super::node;
use super::node::{N, s};
use crate::view::V;
use serde_json::Value;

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

/// A canonical arrow spelling keeps the kind and glyph, though its authored
/// `source` field differs when the result is parsed again.
pub(super) fn same_after_canonicalizing(a: V<'_>, b: V<'_>) -> bool {
    if !has_arrow(a) {
        return false;
    }
    let mut left = a.to_value();
    let mut right = b.to_value();
    normalize_arrow_sources(&mut left);
    normalize_arrow_sources(&mut right);
    node::trees_equal(&left, &right)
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

fn normalize_arrow_sources(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(normalize_arrow_sources),
        Value::Object(fields) => {
            if fields.get("type").and_then(Value::as_str) == Some("smart_punctuation") {
                let canonical = match fields.get("kind").and_then(Value::as_str) {
                    Some("rightwards_arrow") => Some("-->"),
                    Some("leftwards_arrow") => Some("<--"),
                    Some("left_right_arrow") => Some("<-->"),
                    Some("rightwards_double_arrow") => Some("==>"),
                    Some("leftwards_double_arrow") => Some("<=="),
                    Some("left_right_double_arrow") => Some("<==>"),
                    _ => None,
                };
                if let Some(source) = canonical {
                    fields.insert("source".into(), Value::String(source.into()));
                }
            }
            fields.values_mut().for_each(normalize_arrow_sources);
        }
        _ => {}
    }
}
