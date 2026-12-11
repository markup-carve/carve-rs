//! Djot notes, raw blocks and comments restored into the imported tree.

use super::{Sink, djot_note_slots};
use crate::import::value::{Value, arr, obj};
use std::collections::HashMap;

pub(super) fn restore_djot_notes(children: &mut Vec<Value>, sink: &Sink) -> Vec<Option<String>> {
    if sink.djot_positions.is_empty() {
        comment_empty_djot_notes(children);
        return Vec::new();
    }
    let authored = djot_note_slots::take(children, &sink.djot_note_marker);
    let SplitNotes { flow, mut notes } = SplitNotes::take(children);
    let flow_len = flow.len();
    let mut slots: Vec<Vec<(Value, String)>> = vec![Vec::new(); flow_len + 1];
    let mut last = HashMap::new();
    for (index, (label, _)) in sink.djot_positions.iter().enumerate() {
        last.insert(label.as_str(), index);
    }
    for (index, (label, before)) in sink.djot_positions.iter().enumerate() {
        if last.get(label.as_str()) != Some(&index) {
            continue;
        }
        let Some(&ordinal) = sink.djot_numbers.get(label) else {
            continue;
        };
        let note_index = note_index(&notes, label, ordinal, sink);
        if let Some(note) = notes.get_mut(note_index).and_then(Option::take)
            && let Some(slot) = slots.get_mut(
                authored
                    .get(index)
                    .copied()
                    .flatten()
                    .unwrap_or(*before)
                    .min(flow_len),
            )
        {
            slot.push((note, label.clone()));
        }
    }
    let mut placed = PlacedNotes::with_capacity(flow_len + notes.len());
    for (slot, node) in slots.iter_mut().zip(flow) {
        placed.append_slot(slot);
        placed.children.push(node);
    }
    for note in notes.into_iter().flatten() {
        placed.push_note(note, None);
    }
    if let Some(slot) = slots.last_mut() {
        placed.append_slot(slot);
    }
    *children = placed.children;
    comment_empty_djot_notes(children);
    placed.scopes
}

fn note_index(notes: &[Option<Value>], label: &str, ordinal: usize, sink: &Sink) -> usize {
    // The renderer may emit an unreferenced definition after a synthesized
    // undefined note. Match its key or the calls in its body before numbering.
    notes
        .iter()
        .position(|candidate| {
            candidate
                .as_ref()
                .and_then(|note| note.get("key"))
                .and_then(Value::as_str)
                == Some(label)
        })
        .or_else(|| {
            let attrs = sink.djot_note_attrs.as_ref()?;
            notes.iter().position(|candidate| {
                candidate.as_ref().is_some_and(|note| {
                    attrs.note_contains_body_ref(note, label, &sink.djot_numbers)
                })
            })
        })
        .unwrap_or_else(|| ordinal.saturating_sub(1))
}

struct SplitNotes {
    flow: Vec<Value>,
    notes: Vec<Option<Value>>,
}

impl SplitNotes {
    fn take(children: &mut Vec<Value>) -> Self {
        let mut split = Self {
            flow: Vec::new(),
            notes: Vec::new(),
        };
        for node in std::mem::take(children) {
            if node.get("type").and_then(Value::as_str) == Some("footnote") {
                split.notes.push(Some(node));
            } else {
                split.flow.push(node);
            }
        }
        split
    }
}

struct PlacedNotes {
    children: Vec<Value>,
    scopes: Vec<Option<String>>,
}

impl PlacedNotes {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            children: Vec::with_capacity(capacity),
            scopes: Vec::new(),
        }
    }

    fn push_note(&mut self, note: Value, label: Option<String>) {
        self.children.push(note);
        self.scopes.push(label);
    }

    fn append_slot(&mut self, slot: &mut Vec<(Value, String)>) {
        for (note, label) in slot.drain(..) {
            self.push_note(note, Some(label));
        }
    }
}

pub(super) fn comment_empty_djot_notes(children: &mut [Value]) {
    for node in children {
        if node.get("type").and_then(Value::as_str) == Some("footnote")
            && node
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
        {
            node.set(
                "children",
                arr![obj! {"type" => "comment", "form" => "line", "value" => ""}],
            );
        }
    }
}

/// An empty source item or description is a marker plus a comment, as a
/// parse of `- %%` gives (C2-A-186); a childless one has no spelling (C2-W-057).
pub(super) fn fill_empty_items(nodes: &mut [Value]) {
    for node in nodes {
        let is_item = matches!(
            node.get("type").and_then(Value::as_str),
            Some("list_item" | "definition_description")
        );
        let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
            continue;
        };
        if is_item && children.is_empty() {
            children.push(obj! {"type" => "comment", "form" => "line", "value" => ""});
        } else {
            fill_empty_items(children);
        }
    }
}

pub(super) fn raw_placeholder<'a>(node: &Value, sink: &'a Sink) -> Option<&'a (String, String)> {
    let value = node.get("value")?.as_str()?;
    let index = value
        .strip_prefix("<!--")?
        .strip_prefix(sink.marker.as_str())?
        .trim_end_matches('\n')
        .strip_suffix("-->")?
        .parse::<usize>()
        .ok()?;
    sink.raw.get(index)
}

/// The raw block or comment that an inline placeholder stands for.
pub(super) fn inline_placeholder<'a>(node: &Value, sink: &'a Sink) -> Option<&'a (String, String)> {
    (node.get("type").and_then(Value::as_str) == Some("raw_inline"))
        .then(|| raw_placeholder(node, sink))
        .flatten()
}

pub(super) fn is_break(node: &Value) -> bool {
    matches!(
        node.get("type").and_then(Value::as_str),
        Some("soft_break" | "hard_break")
    )
}

pub(super) fn flush_raw_run(out: &mut Vec<Value>, paragraph: &Value, run: &mut Vec<Value>) {
    let leading = run.iter().take_while(|node| is_break(node)).count();
    let trailing = run.iter().rev().take_while(|node| is_break(node)).count();
    run.truncate(run.len().saturating_sub(trailing));
    run.drain(..leading.min(run.len()));
    if !run.is_empty() {
        let mut block = paragraph.clone();
        block.set("children", Value::Array(std::mem::take(run)));
        out.push(block);
    }
}

pub(super) fn paragraph_inlines(node: &Value) -> Option<&Vec<Value>> {
    (node.get("type").and_then(Value::as_str) == Some("paragraph"))
        .then(|| node.get("children").and_then(Value::as_array))
        .flatten()
}

/// A tight item has no `<p>`, so a block that interrupts its paragraph reaches the tree
/// inside it. The placeholder splits the paragraph again; a GFM line comment below text stays.
pub(super) fn split_raw_blocks(nodes: &mut Vec<Value>, sink: &Sink) {
    let holds_block = |node: &Value| {
        paragraph_inlines(node).is_some_and(|inlines| {
            inlines
                .iter()
                .any(|inline| inline_placeholder(inline, sink).is_some())
        })
    };
    if !nodes.iter().any(holds_block) {
        return;
    }
    let mut out = Vec::with_capacity(nodes.len());
    for node in std::mem::take(nodes) {
        match paragraph_inlines(&node).filter(|_| holds_block(&node)) {
            Some(inlines) => split_paragraph(&mut out, &node, inlines, sink),
            None => out.push(node),
        }
    }
    *nodes = out;
}

pub(super) fn split_paragraph(out: &mut Vec<Value>, node: &Value, inlines: &[Value], sink: &Sink) {
    // Cloning the original paragraph for every segment would copy its inline list repeatedly.
    let mut base = node.clone();
    base.set("children", Value::Array(Vec::new()));
    let mut run = Vec::new();
    for (at, inline) in inlines.iter().enumerate() {
        let Some(kept) = inline_placeholder(inline, sink) else {
            run.push(inline.clone());
            continue;
        };
        if is_line_comment(kept, sink) && !run.iter().all(is_break) {
            run.push(inline.clone());
            // A line comment runs to the end of its line.
            if inlines.get(at + 1).is_some_and(|next| !is_break(next)) {
                run.push(obj! {"type" => "soft_break"});
            }
            continue;
        }
        flush_raw_run(out, &base, &mut run);
        let marker = inline
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default();
        out.push(
            obj! {"type" => "raw_block", "format" => "html", "value" => format!("{marker}\n")},
        );
    }
    flush_raw_run(out, &base, &mut run);
}

pub(super) fn kept_comment((format, value): &(String, String), sink: &Sink) -> Option<Value> {
    (sink.gfm && format == "html")
        .then(|| gfm_comment(value))
        .flatten()
}

pub(super) fn is_line_comment(kept: &(String, String), sink: &Sink) -> bool {
    kept_comment(kept, sink)
        .is_some_and(|comment| comment.get("form").and_then(Value::as_str) == Some("line"))
}

pub(super) fn restore(nodes: &mut Vec<Value>, sink: &Sink) {
    split_raw_blocks(nodes, sink);
    for node in nodes {
        let block = node.get("type").and_then(Value::as_str) == Some("raw_block");
        let kept = if block {
            raw_placeholder(node, sink)
        } else {
            inline_placeholder(node, sink)
        };
        if let Some(kept) = kept {
            restore_raw(node, block, kept, sink);
            continue;
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            restore(children, sink);
        }
    }
}

pub(super) fn restore_raw(node: &mut Value, block: bool, kept: &(String, String), sink: &Sink) {
    if let Some(comment) = kept_comment(kept, sink) {
        *node = comment;
        return;
    }
    let (format, value) = kept;
    let value = if !block {
        value.strip_suffix('\n').unwrap_or(value).to_string()
    } else if value.ends_with('\n') {
        value.clone()
    } else {
        format!("{value}\n")
    };
    node.set("format", format.as_str());
    node.set("value", value);
}

pub(super) fn gfm_comment(value: &str) -> Option<Value> {
    let inner = value.trim().strip_prefix("<!--")?.strip_suffix("-->")?;
    if inner.contains("<!--") || inner.contains("-->") {
        return None;
    }
    let form = if inner.contains('\n') {
        "block"
    } else {
        "line"
    };
    Some(obj! {"type" => "comment", "form" => form, "value" => inner.trim()})
}

/// The children of the last item of `list`. With `nested`, those of the innermost last item,
/// which reads a line comment below it (C2-B-138).
pub(super) fn comment_item(list: &mut Value, nested: bool) -> Option<&mut Vec<Value>> {
    let mut children = last_item(list)?;
    while nested && children.last().is_some_and(is_filled_list) {
        children = last_item(children.last_mut()?)?;
    }
    Some(children)
}

pub(super) fn last_item(list: &mut Value) -> Option<&mut Vec<Value>> {
    let items = list.get_mut("children")?.as_array_mut()?;
    items.last_mut()?.get_mut("children")?.as_array_mut()
}

pub(super) fn is_filled_list(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("list")
        && node
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
}

pub(super) fn attach_list_comments(nodes: &mut Vec<Value>) {
    for node in nodes.iter_mut() {
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            attach_list_comments(children);
        }
    }
    let mut at = 1;
    while at < nodes.len() {
        let follows_list = nodes.get(at - 1).is_some_and(is_filled_list)
            && nodes
                .get(at)
                .and_then(|node| node.get("type"))
                .and_then(Value::as_str)
                == Some("comment");
        if follows_list {
            let comment = nodes.remove(at);
            let nested = comment.get("form").and_then(Value::as_str) == Some("line");
            if let Some(children) = nodes
                .get_mut(at - 1)
                .and_then(|list| comment_item(list, nested))
            {
                children.push(comment);
            }
        } else {
            at += 1;
        }
    }
}
