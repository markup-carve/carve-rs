//! carve#7040: djot.js drops a braced comment and keeps the space after it,
//! which the HTML reading trims at a block start or line start. A marker the
//! input does not spell carries that space through the HTML; the tree then
//! spells it as an empty braced comment before the space.

use crate::import::value::{Value, obj};
use crate::jotdown::{Container, Event};

/// A marker absent from the input, or `None` when the input has no comment.
pub(super) fn marker(input: &str) -> Option<String> {
    if !input.contains("{%") {
        return None;
    }
    if let Some(c) = ['Q', 'Z', 'J', 'X']
        .into_iter()
        .find(|c| !input.contains(*c))
    {
        return Some(c.to_string());
    }
    if let Some(c) = ('\u{E000}'..='\u{F8FF}').find(|c| !input.contains(*c)) {
        return Some(c.to_string());
    }
    let mut marker = String::from("\u{E000}\u{E000}");
    while input.contains(&marker) {
        marker = marker.repeat(2);
    }
    Some(marker)
}

/// Marks a text that opens with a space or tab at the start of a block's text
/// or after a line break, where djot.js leaves one only behind a comment.
pub(super) fn mark(events: &mut [Event<'_>], marker: Option<&str>) {
    let Some(marker) = marker else {
        return;
    };
    let mut at_start = false;
    for event in events.iter_mut() {
        match event {
            Event::Attributes(_) => continue,
            Event::Str(text) if at_start && text.starts_with([' ', '\t']) => {
                *text = format!("{marker}{text}").into();
            }
            _ => {}
        }
        at_start = matches!(
            event,
            Event::Softbreak
                | Event::Hardbreak
                | Event::Start(
                    Container::Paragraph
                        | Container::Heading { .. }
                        | Container::TableCell { .. }
                        | Container::Caption
                        | Container::DescriptionTerm,
                    _,
                )
        );
    }
}

/// Removes the marker; a text that opens with it at the start of its parent or
/// after a break gets an empty braced comment in front.
pub(super) fn restore(nodes: &mut Vec<Value>, marker: &str) {
    let mut restored = Vec::with_capacity(nodes.len());
    let mut after_break = true;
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
        Value::String(text) if text.contains(marker) => *text = text.replace(marker, ""),
        Value::Array(items) => {
            for item in items {
                strip(item, marker);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields.iter_mut() {
                match value {
                    Value::Array(children) if key == "children" => restore(children, marker),
                    _ => strip(value, marker),
                }
            }
        }
        _ => {}
    }
}
