//! C2-M-091: a note whose key no Carve label can hold takes its number as the
//! key, or the next free one (carve#7491). Ported from carve-js `note-keys.ts`.

use crate::import::value::Value;
use std::collections::{HashMap, HashSet};

/// C2-I-077: a space or no-break space before `%%` opens a line comment.
fn spellable(key: &str) -> bool {
    !key.contains(" %%") && !key.contains("\u{a0}%%")
}

pub(super) fn respell(children: &mut [Value]) {
    let keys: Vec<String> = children
        .iter()
        .filter(|node| node["type"] == "footnote")
        .filter_map(|node| node["key"].as_str().map(str::to_string))
        .collect();
    if keys.iter().all(|key| spellable(key)) {
        return;
    }
    let taken: HashSet<&str> = keys.iter().map(String::as_str).collect();
    let mut renamed = HashMap::new();
    let mut last = 0usize;
    for (key, number) in numbers(children, &keys) {
        if spellable(&key) {
            continue;
        }
        last = (last + 1).max(number);
        while taken.contains(last.to_string().as_str()) {
            last += 1;
        }
        renamed.insert(key, last.to_string());
    }
    visit_mut(children, &mut |node| {
        if matches!(node["type"].as_str(), Some("footnote" | "footnote_ref"))
            && let Some(new) = node["key"].as_str().and_then(|key| renamed.get(key))
        {
            node.set("key", new.clone());
        }
    });
}

/// The number of each note key in reading order; a note without a call comes
/// after the called ones, and an inline note takes a number of its own.
fn numbers(children: &[Value], keys: &[String]) -> Vec<(String, usize)> {
    let notes: HashMap<&str, &Value> = children
        .iter()
        .filter(|node| node["type"] == "footnote")
        .filter_map(|node| node["key"].as_str().map(|key| (key, node)))
        .collect();
    let mut state = Numbers::default();
    let flow: Vec<&Value> = children
        .iter()
        .filter(|node| node["type"] != "footnote")
        .collect();
    state.read(flow, &notes);
    let mut at = 0;
    state.read_called(&mut at, &notes);
    for key in keys {
        state.call(key, &notes);
        state.read_called(&mut at, &notes);
    }
    state.order
}

#[derive(Default)]
struct Numbers<'a> {
    order: Vec<(String, usize)>,
    seen: HashSet<String>,
    called: Vec<&'a Value>,
    last: usize,
}

impl<'a> Numbers<'a> {
    fn call(&mut self, key: &str, notes: &HashMap<&str, &'a Value>) {
        let Some(&note) = notes.get(key) else {
            return;
        };
        if !self.seen.insert(key.to_string()) {
            return;
        }
        self.last += 1;
        self.order.push((key.to_string(), self.last));
        self.called.push(note);
    }

    /// Reads the body of each note called since `at`, which may call more.
    fn read_called(&mut self, at: &mut usize, notes: &HashMap<&str, &'a Value>) {
        while let Some(note) = self.called.get(*at).copied() {
            *at += 1;
            let body: Vec<&Value> = note["children"]
                .as_array()
                .map(|nodes| nodes.iter().collect())
                .unwrap_or_default();
            self.read(body, notes);
        }
    }

    fn read(&mut self, nodes: Vec<&'a Value>, notes: &HashMap<&str, &'a Value>) {
        let mut pending: Vec<&'a Value> = nodes.into_iter().rev().collect();
        while let Some(node) = pending.pop() {
            match node["type"].as_str() {
                Some("inline_footnote") => self.last += 1,
                Some("footnote_ref") => {
                    if let Some(key) = node["key"].as_str() {
                        self.call(key, notes);
                    }
                }
                _ => {}
            }
            let start = pending.len();
            for_each_slot(node, |child| pending.push(child));
            if let Some(added) = pending.get_mut(start..) {
                added.reverse();
            }
        }
    }
}

/// The node slots in source order: a title before the children.
fn for_each_slot<'a>(node: &'a Value, mut visit: impl FnMut(&'a Value)) {
    let Some(map) = node.as_object() else {
        return;
    };
    let title = map.get("title").and_then(Value::as_array);
    for child in title.into_iter().flatten() {
        visit(child);
    }
    for (name, value) in map.iter() {
        if matches!(name.as_str(), "title" | "attrs") {
            continue;
        }
        if let Some(items) = value.as_array() {
            items
                .iter()
                .filter(|item| item.is_object())
                .for_each(&mut visit);
        }
    }
}

fn visit_mut(nodes: &mut [Value], visit: &mut impl FnMut(&mut Value)) {
    for node in nodes {
        visit(node);
        if let Some(map) = node.as_object_mut() {
            for (_, value) in map.iter_mut() {
                if let Some(items) = value.as_array_mut() {
                    visit_mut(items, visit);
                }
            }
        }
    }
}
