//! carve#7576: a Djot footnote definition keeps its authored place among the
//! top-level blocks. A placeholder comment at that place travels through the
//! HTML reading, so a block the import drops cannot shift the definition.

use crate::import::value::Value;
use crate::jotdown::{Attributes, Container, Event};

/// A one-character marker `input` does not hold: the HTML tokenizer reads a
/// short comment much faster than the long raw placeholder prefix.
pub(super) fn marker(input: &str, fallback: &str) -> String {
    ('\u{E100}'..='\u{F8FF}')
        .find(|c| !input.contains(*c))
        .map_or_else(|| format!("{fallback}n"), String::from)
}

/// Puts one placeholder per footnote definition, in definition order, into the
/// flow: before a top-level definition, or after the top-level block or the
/// note body that holds a nested one.
pub(super) fn mark<'s>(events: Vec<Event<'s>>, marker: &str) -> Vec<Event<'s>> {
    if !has_textless_paragraph(&events) {
        return events;
    }
    let mut walk = Walk::default();
    let mut marked = Vec::with_capacity(events.len());
    for event in events {
        let flush = walk.step(&event, &mut marked, marker);
        marked.push(event);
        if flush {
            for index in walk.pending.drain(..) {
                push_placeholder(&mut marked, marker, index);
            }
        }
    }
    for index in walk.pending {
        push_placeholder(&mut marked, marker, index);
    }
    marked
}

#[derive(Default)]
struct Walk {
    flow_depth: usize,
    note_depth: usize,
    next: usize,
    pending: Vec<usize>,
}

impl Walk {
    /// Tracks `event`; true when the pending placeholders go after it.
    fn step(&mut self, event: &Event<'_>, marked: &mut Vec<Event<'_>>, marker: &str) -> bool {
        match event {
            Event::Start(Container::Footnote { .. }, _) => {
                if self.flow_depth == 0 && self.note_depth == 0 {
                    push_placeholder(marked, marker, self.next);
                } else {
                    self.pending.push(self.next);
                }
                self.next += 1;
                self.note_depth += 1;
                false
            }
            Event::End(Container::Footnote { .. }) => {
                self.note_depth = self.note_depth.saturating_sub(1);
                self.note_depth == 0 && self.flow_depth == 0
            }
            Event::Start(c, _) if self.note_depth == 0 && in_flow(c) => {
                self.flow_depth += 1;
                false
            }
            Event::End(c) if self.note_depth == 0 && in_flow(c) => {
                self.flow_depth = self.flow_depth.saturating_sub(1);
                self.flow_depth == 0
            }
            _ => false,
        }
    }
}

/// Only a top-level paragraph without text can vanish in the HTML reading;
/// without one, the block count of `record_djot_note_positions` is exact.
fn has_textless_paragraph(events: &[Event<'_>]) -> bool {
    let mut depth = 0usize;
    // Inside a top-level paragraph: whether it has shown text yet.
    let mut paragraph: Option<bool> = None;
    for event in events {
        match (event, paragraph) {
            (Event::Start(Container::Paragraph, _), None) if depth == 0 => paragraph = Some(false),
            (Event::End(Container::Paragraph), Some(text)) => {
                if !text {
                    return true;
                }
                paragraph = None;
            }
            (_, Some(false)) => paragraph = Some(shows_text(event)),
            (Event::Start(c, _), None) if in_flow(c) => depth += 1,
            (Event::End(c), None) if in_flow(c) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

fn shows_text(event: &Event<'_>) -> bool {
    match event {
        Event::Str(s) => !s.trim().is_empty(),
        Event::Start(..) | Event::End(..) | Event::Softbreak | Event::Hardbreak => false,
        _ => true,
    }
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
    events.push(Event::Str(format!("<!--{marker}{index}-->\n").into()));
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
                    if let Some(slot) = slots.get_mut(index) {
                        *slot = Some(kept.len());
                    }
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
    let prefix = format!("<!--{marker}");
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
