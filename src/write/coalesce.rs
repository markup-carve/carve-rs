//! Adjacent plain text nodes of an imported tree joined before the write.

use super::Value;
use super::{TEXT_AT, table};
use crate::shared_value::Value as Imp;
use crate::view::V;

/// C2-A-040: a run of unadorned text nodes has one value for writing.
/// Keep one empty node where the whole run is empty, so its loss remains visible.
#[derive(Default)]
pub(super) struct Coalesced {
    pub(super) kept: std::collections::HashMap<String, Vec<usize>>,
    pub(super) offsets: std::collections::HashMap<String, usize>,
}

impl Coalesced {
    /// Whether no text was joined.
    pub(super) fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// The path in the tree as supplied. A lost text value with its offset behind [`TEXT_AT`] is
    /// reported at the joined text that holds that offset.
    pub(super) fn remap(&self, path: &str) -> String {
        let (path, at) = path
            .split_once(TEXT_AT)
            .map_or((path, None), |(p, at)| (p, at.parse::<usize>().ok()));
        let mut original = String::new();
        let mut result = String::new();
        let steps: Vec<&str> = path.split('/').skip(1).collect();
        for (n, step) in steps.iter().enumerate() {
            let old = self.kept.get(&original).and_then(|indices| {
                step.parse::<usize>()
                    .ok()
                    .and_then(|index| indices.get(index))
            });
            let old = match (old, at) {
                (Some(&first), Some(at)) if n + 2 == steps.len() => {
                    Some(self.piece_at(&original, first, at))
                }
                (old, _) => old.copied(),
            };
            original.push('/');
            if let Some(index) = old {
                original.push_str(&index.to_string());
            } else {
                original.push_str(step);
            }
            result.push('/');
            if let Some(index) = old {
                result.push_str(&index.to_string());
            } else {
                result.push_str(step);
            }
        }
        result
    }

    /// The index in `parent` of the joined text that holds offset `at` of the run that starts at `first`.
    fn piece_at(&self, parent: &str, first: usize, at: usize) -> usize {
        let mut index = first;
        while self
            .offsets
            .get(&format!("{parent}/{}", index + 1))
            .is_some_and(|start| *start <= at)
        {
            index += 1;
        }
        index
    }

    pub(super) fn forward(&self, path: &str) -> String {
        let mut original = String::new();
        let mut result = String::new();
        for step in path.split('/').skip(1) {
            let mapped = self.kept.get(&original).and_then(|indices| {
                step.parse::<usize>().ok().map(|index| {
                    indices
                        .partition_point(|kept| *kept <= index)
                        .saturating_sub(1)
                })
            });
            original.push('/');
            original.push_str(step);
            result.push('/');
            if let Some(index) = mapped {
                result.push_str(&index.to_string());
            } else {
                result.push_str(step);
            }
        }
        result
    }
}

pub(super) fn plain_text_value(node: &Value) -> Option<&str> {
    let map = node.as_object()?;
    (map.len() == 2 && map.get("type")?.as_str()? == "text")
        .then(|| map.get("value").and_then(Value::as_str))
        .flatten()
}

pub(super) fn coalesce_text_list(
    nodes: &mut Vec<Value>,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    let original_len = nodes.len();
    let mut retained = Vec::with_capacity(original_len);
    let mut source = std::mem::take(nodes).into_iter().enumerate().peekable();
    while let Some((index, mut node)) = source.next() {
        if let Some(first) = plain_text_value(&node) {
            let mut joined = first.to_string();
            while source
                .peek()
                .and_then(|(_, next)| plain_text_value(next))
                .is_some()
            {
                if let Some((next_index, next)) = source.next()
                    && let Some(piece) = plain_text_value(&next)
                {
                    offsets.insert(format!("{path}/{next_index}"), joined.len());
                    joined.push_str(piece);
                }
            }
            if let Some(value) = node.get_mut("value") {
                *value = Value::String(joined);
            }
        }
        retained.push(index);
        nodes.push(node);
    }
    if retained.len() != original_len || retained.iter().enumerate().any(|(i, old)| i != *old) {
        kept.insert(path.to_string(), retained);
    }
}

pub(super) fn restore_table_form(
    value: &mut Value,
    original_table: Option<Value>,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    if let Some(original) = original_table
        && table::writes_delimited(V::Json(&original), None)
            != table::writes_delimited(V::Json(value), None)
    {
        *value = original;
        let prefix = format!("{path}/");
        kept.retain(|at, _| at != path && !at.starts_with(&prefix));
        offsets.retain(|at, _| at != path && !at.starts_with(&prefix));
    }
}

pub(super) fn coalesce_plain_text(
    value: &mut Value,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    let original_table = (value.get("type").and_then(Value::as_str) == Some("table")
        && has_adjacent_plain_text(value))
    .then(|| value.clone());
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                coalesce_plain_text(
                    child,
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    kept,
                    offsets,
                );
            }
            restore_table_form(value, original_table, path, kept, offsets);
        }
        Value::Array(nodes) => {
            for (index, child) in nodes.iter_mut().enumerate() {
                coalesce_plain_text(child, &format!("{path}/{index}"), kept, offsets);
            }
            coalesce_text_list(nodes, path, kept, offsets);
        }
        _ => {}
    }
}

/// A text node with no field but its value.
pub(super) fn is_plain_text(node: &Value) -> bool {
    node.as_object().is_some_and(|m| {
        m.len() == 2
            && m.get("type").and_then(Value::as_str) == Some("text")
            && m.get("value").and_then(Value::as_str).is_some()
    })
}

/// [`is_plain_text`] of an import value.
pub(super) fn is_plain_imp_text(node: &Imp) -> bool {
    node.as_object().is_some_and(|m| {
        m.len() == 2
            && m.get("type").and_then(Imp::as_str) == Some("text")
            && m.get("value").and_then(Imp::as_str).is_some()
    })
}

pub(super) fn has_adjacent_plain_text(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().any(has_adjacent_plain_text),
        Value::Array(nodes) => {
            nodes.windows(2).any(|pair| {
                pair.first().is_some_and(is_plain_text) && pair.get(1).is_some_and(is_plain_text)
            }) || nodes.iter().any(has_adjacent_plain_text)
        }
        _ => false,
    }
}
