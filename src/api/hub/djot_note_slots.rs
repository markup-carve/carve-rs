//! carve#7576: a Djot footnote definition keeps its authored place among the
//! top-level blocks. A placeholder comment at that place travels through the
//! HTML reading, so a block the import drops cannot shift the definition.

use crate::import::value::Value;
use crate::jotdown::{Attributes, Container, Event};

/// Puts one placeholder per footnote definition, in definition order, into the
/// flow: before a top-level definition, or after the top-level block or the
/// note body that holds a nested one.
pub(super) fn mark<'s>(events: Vec<Event<'s>>, marker: &str) -> Vec<Event<'s>> {
    let mut marked = Vec::with_capacity(events.len());
    let mut flow_depth = 0usize;
    let mut note_depth = 0usize;
    let mut next = 0usize;
    let mut pending = Vec::new();
    for event in events {
        let mut flush = false;
        match &event {
            Event::Start(Container::Footnote { .. }, _) => {
                if flow_depth == 0 && note_depth == 0 {
                    push_placeholder(&mut marked, marker, next);
                } else {
                    pending.push(next);
                }
                next += 1;
                note_depth += 1;
            }
            Event::End(Container::Footnote { .. }) => {
                note_depth = note_depth.saturating_sub(1);
                flush = note_depth == 0 && flow_depth == 0;
            }
            Event::Start(c, _) if note_depth == 0 && in_flow(c) => flow_depth += 1,
            Event::End(c) if note_depth == 0 && in_flow(c) => {
                flow_depth = flow_depth.saturating_sub(1);
                flush = flow_depth == 0;
            }
            _ => {}
        }
        marked.push(event);
        if flush {
            for index in pending.drain(..) {
                push_placeholder(&mut marked, marker, index);
            }
        }
    }
    for index in pending {
        push_placeholder(&mut marked, marker, index);
    }
    marked
}

/// Sections are written only as heading carriers and are read through.
fn in_flow(container: &Container<'_>) -> bool {
    container.is_block() && !matches!(container, Container::Document | Container::Section { .. })
}

fn push_placeholder(events: &mut Vec<Event<'_>>, marker: &str, index: usize) {
    let raw = || Container::RawBlock {
        format: "html".into(),
    };
    events.push(Event::Start(raw(), Attributes::new()));
    events.push(Event::Str(format!("<!--{marker}n{index}-->\n").into()));
    events.push(Event::End(raw()));
}

/// Removes the placeholders from the top-level `children` and returns, per
/// definition index, the number of remaining blocks before its place.
pub(super) fn take(children: &mut Vec<Value>, marker: &str) -> Vec<Option<usize>> {
    let mut slots = Vec::new();
    let mut kept = Vec::with_capacity(children.len());
    for node in std::mem::take(children) {
        match indices(&node, marker) {
            Some(found) => {
                for index in found {
                    if slots.len() <= index {
                        slots.resize(index + 1, None);
                    }
                    slots[index] = Some(kept.len());
                }
            }
            None => kept.push(node),
        }
    }
    *children = kept;
    slots
}

/// The definition indices of a raw block that holds only placeholders.
fn indices(node: &Value, marker: &str) -> Option<Vec<usize>> {
    if node.get("type").and_then(Value::as_str) != Some("raw_block") {
        return None;
    }
    let value = node.get("value").and_then(Value::as_str)?;
    let prefix = format!("<!--{marker}n");
    let mut found = Vec::new();
    for part in value.split_whitespace() {
        let index = part
            .strip_prefix(prefix.as_str())?
            .strip_suffix("-->")?
            .parse()
            .ok()?;
        found.push(index);
    }
    (!found.is_empty()).then_some(found)
}
