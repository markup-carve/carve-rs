//! The labels and the order of the notes of a GFM import.

use super::{Evidence, case_fold, percent_decode};
use crate::import::value::Value;
use std::collections::{HashMap, HashSet};

/// Finds the note of `evidence.notes` that a key read from a comrak id names.
struct NoteLabels {
    /// By the id comrak writes, which keeps an authored percent escape as it is.
    ids: HashMap<String, usize>,
    folded: HashMap<String, usize>,
    decoded: HashMap<String, usize>,
}

impl NoteLabels {
    fn new(labels: &[String]) -> Self {
        let mut found = Self {
            ids: HashMap::new(),
            folded: HashMap::new(),
            decoded: HashMap::new(),
        };
        for (at, label) in labels.iter().enumerate() {
            found.ids.entry(comrak_id(label)).or_insert(at);
            found.folded.entry(comrak_key(label)).or_insert(at);
            if label.contains('%') {
                let decoded = comrak_key(&percent_decode(label));
                found.decoded.entry(decoded).or_insert(at);
            }
        }
        found
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.ids
            .get(key)
            .or_else(|| {
                let decoded = comrak_key(&percent_decode(key));
                self.folded
                    .get(&decoded)
                    .or_else(|| self.decoded.get(&decoded))
            })
            .copied()
    }
}

/// The id comrak writes for a note label, read back from the HTML.
fn comrak_id(label: &str) -> String {
    let mut out = String::new();
    // Writing to a string cannot fail.
    let _ = comrak::html::escape_href(&mut out, &folded_spaces(label), false);
    out.replace("&#x27;", "'").replace("&amp;", "&")
}

fn folded_spaces(label: &str) -> String {
    label
        .split([' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The key comrak gives a note label: Unicode whitespace folded, unlike GFM's label match.
fn comrak_key(label: &str) -> String {
    case_fold(
        &label
            .split(char::is_whitespace)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// The HTML note section lists notes by first reference; the top-level
/// definitions go back into the source order of their first definition (carve#7142).
pub(super) fn order_notes_by_source(children: &mut [Value], evidence: &Evidence) {
    let slots: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| child["type"] == "footnote")
        .map(|(at, _)| at)
        .collect();
    if slots.len() < 2 {
        return;
    }
    let labels = NoteLabels::new(&evidence.notes);
    let rank = |node: &Value| {
        labels
            .find(node["key"].as_str().unwrap_or(""))
            .unwrap_or(evidence.notes.len())
    };
    let mut notes: Vec<Value> = slots
        .iter()
        .map(|&at| children.get_mut(at).map(Value::take).unwrap_or_default())
        .collect();
    notes.sort_by_key(rank);
    for (at, note) in slots.into_iter().zip(notes) {
        if let Some(slot) = children.get_mut(at) {
            *slot = note;
        }
    }
}

/// Each note and reference takes its first definition's label as written,
/// whitespace folded (carve#7172, C2-I-079); the HTML id percent-encodes it.
pub(super) fn restore_note_labels(children: &mut [Value], evidence: &Evidence) {
    if evidence.notes.is_empty() {
        return;
    }
    let labels = NoteLabels::new(&evidence.notes);
    // A table cell keeps an encoded bare `|`, which would split the cell; a
    // label that escapes it stays as written (carve#7255).
    let bare_pipe = |label: &str| label.contains('|') && !label.contains("\\|");
    let in_tables = if evidence.notes.iter().any(|label| bare_pipe(label)) {
        called_in_tables(children, &labels)
    } else {
        HashSet::new()
    };
    let written: Vec<Option<String>> = evidence
        .notes
        .iter()
        .enumerate()
        .map(|(at, label)| {
            let split = bare_pipe(label) && in_tables.contains(&at);
            (!split).then(|| folded_spaces(label))
        })
        .collect();
    let mut pending: Vec<&mut Value> = children.iter_mut().collect();
    while let Some(node) = pending.pop() {
        if node.is_object()
            && matches!(node["type"].as_str(), Some("footnote" | "footnote_ref"))
            && let Some(key) = node["key"].as_str()
            && let Some(Some(label)) = labels.find(key).and_then(|at| written.get(at))
        {
            node.set("key", label.clone());
        }
        match node {
            Value::Array(items) => pending.extend(items.iter_mut()),
            Value::Object(map) => pending.extend(
                map.values_mut()
                    .filter(|value| value.is_array() || value.is_object()),
            ),
            _ => {}
        }
    }
}

/// The notes that a call in a table names.
fn called_in_tables(children: &[Value], labels: &NoteLabels) -> HashSet<usize> {
    let mut called = HashSet::new();
    let mut pending: Vec<(&Value, bool)> = children.iter().map(|child| (child, false)).collect();
    while let Some((node, in_table)) = pending.pop() {
        let in_table = in_table || node["type"] == "table";
        if in_table && node["type"] == "footnote_ref" {
            called.extend(node["key"].as_str().and_then(|key| labels.find(key)));
        }
        match node {
            Value::Array(items) => pending.extend(items.iter().map(|item| (item, in_table))),
            Value::Object(map) => pending.extend(map.values().map(|value| (value, in_table))),
            _ => {}
        }
    }
    called
}
