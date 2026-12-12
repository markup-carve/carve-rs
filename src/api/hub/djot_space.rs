//! carve#7040: djot.js drops a braced comment and keeps the space after it,
//! which the HTML reading trims at a block start or line start. A marker the
//! input does not spell carries that space through the HTML; the tree then
//! spells it as an empty braced comment before the space.

use crate::import::value::{Value, obj};
use crate::jotdown::Event;

/// A marker absent from the input, or `None` when the input has no comment.
pub(super) fn marker(input: &str, note_marker: &str) -> Option<String> {
    if !input.contains("{%") {
        return None;
    }
    if let Some(c) = ['Q', 'Z', 'J', 'X']
        .into_iter()
        .find(|c| !input.contains(*c) && !note_marker.contains(*c))
    {
        return Some(c.to_string());
    }
    if let Some(c) =
        ('\u{E000}'..='\u{F8FF}').find(|c| !input.contains(*c) && !note_marker.contains(*c))
    {
        return Some(c.to_string());
    }
    let mut marker = String::from("\u{E000}\u{E000}");
    while input.contains(&marker) || note_marker.contains(&marker) {
        marker = marker.repeat(2);
    }
    Some(marker)
}

/// Candidate comment closers, found once so each event does not rescan the document prefix.
pub(super) fn comment_ends(source: &str, enabled: bool) -> Vec<usize> {
    let mut ends = Vec::new();
    if !enabled {
        return ends;
    }
    let mut from = 0;
    for (close, _) in source.match_indices("%}") {
        if source[from..close].contains("{%") {
            ends.push(close + 2);
        }
        from = close + 2;
    }
    ends
}

/// A space after a dropped comment needs a carrier through the HTML import.
/// Source offsets distinguish it from an unrelated indented line elsewhere.
pub(super) fn mark_text(
    event: &mut Event<'_>,
    source: &str,
    at: usize,
    marker: Option<&str>,
    comment_ends: &[usize],
) {
    let (Some(marker), Event::Str(text)) = (marker, event) else {
        return;
    };
    if !text.starts_with([' ', '\t']) {
        return;
    }
    let index = comment_ends.partition_point(|&end| end <= at);
    let Some(&close) = index.checked_sub(1).and_then(|i| comment_ends.get(i)) else {
        return;
    };
    if source[close..at].trim().is_empty() {
        *text = format!("{marker}{text}").into();
    }
}

/// Removes the marker; a text that opens with it at the start of its parent or
/// after a break gets an empty braced comment in front.
pub(super) fn restore(nodes: &mut Vec<Value>, marker: &str, parent_is_block: bool) {
    let mut restored = Vec::with_capacity(nodes.len());
    let mut after_break = parent_is_block;
    for mut node in std::mem::take(nodes) {
        let ty = node.get("type").and_then(Value::as_str).unwrap_or("");
        let breaks = matches!(ty, "soft_break" | "hard_break");
        if ty == "text"
            && after_break
            && node
                .get("value")
                .and_then(Value::as_str)
                .is_some_and(|v| v.starts_with(marker))
        {
            restored.push(obj! {"type" => "comment", "form" => "braced", "value" => ""});
        }
        strip(&mut node, marker);
        after_break = breaks;
        restored.push(node);
    }
    *nodes = restored;
}

fn strip(node: &mut Value, marker: &str) {
    match node {
        Value::String(text) if text.contains(marker) => *text = text.replace(marker, "").into(),
        Value::Array(items) => {
            for item in items {
                strip(item, marker);
            }
        }
        Value::Object(fields) => {
            let parent_is_block = !fields
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|ty| {
                    matches!(
                        ty,
                        "strong"
                            | "emphasis"
                            | "link"
                            | "image"
                            | "span"
                            | "underline"
                            | "delete"
                            | "strike"
                            | "insert"
                            | "highlight"
                            | "subscript"
                            | "superscript"
                    )
                });
            for (key, value) in fields.iter_mut() {
                match value {
                    Value::Array(children) if key == "children" => {
                        restore(children, marker, parent_is_block);
                    }
                    _ => strip(value, marker),
                }
            }
        }
        _ => {}
    }
}
