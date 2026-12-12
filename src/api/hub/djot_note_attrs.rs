//! carve#7573: the Djot HTML bridge writes the generated `href` and `role` of a note
//! call before its authored attributes, so the HTML importer keeps the generated ones.
//! The authored attributes are read from the Djot events and put back on the
//! imported note references, per label in source order.

use crate::import::value::{Map, Value};
use crate::jotdown::{AttributeKind, Attributes, Container, Event};
use std::collections::{HashMap, HashSet};

/// The keys the generated note markup owns; the importer drops them from the HTML.
const CALL_MARKER: &str = "data-carve-note-call";
const GENERATED_KEYS: [&str; 4] = ["role", "href", "data-footnote-ref", CALL_MARKER];

#[derive(Clone, Default)]
struct Authored {
    id: Option<String>,
    pairs: Vec<(String, String)>,
}

#[derive(Default)]
pub(crate) struct NoteAttrs {
    by_label: HashMap<(String, Option<String>), Vec<Authored>>,
    marked: HashMap<String, Authored>,
    marker_key: String,
    /// Definition-only calls to one label can be restored in authored order.
    global: HashMap<String, Vec<Authored>>,
    /// Each label once, in the order of its first call.
    labels: Vec<String>,
    labels_seen: HashSet<String>,
    /// Definition labels kept by the renderer, in authored order.
    bodies: Vec<String>,
    body_labels: HashSet<String>,
}

impl Authored {
    fn is_empty(&self) -> bool {
        self.id.is_none() && self.pairs.is_empty()
    }

    fn read(attrs: &Attributes<'_>) -> Self {
        let mut authored = Self::default();
        for (key, value) in attrs.unique_pairs() {
            match key {
                "id" => authored.id = Some(value.to_string()),
                "class" => {}
                _ => authored.pairs.push((key.to_owned(), value.to_string())),
            }
        }
        authored
    }
}

/// One note call: its folded label, its attributes, and the definition body holding it.
struct Call {
    label: String,
    authored: Authored,
    body: Option<usize>,
    event_index: usize,
}

/// The note calls of the Djot events, in source order.
#[derive(Default)]
struct Calls {
    entries: Vec<Call>,
    /// The label of each definition body, in source order.
    bodies: Vec<String>,
    /// The body of each label that the renderer keeps: a later definition replaces an earlier one.
    kept: HashMap<String, usize>,
}

impl Calls {
    fn read(events: &[Event<'_>]) -> Self {
        let mut calls = Self::default();
        let mut image_depth = 0usize;
        let mut open: Vec<usize> = Vec::new();
        for (event_index, event) in events.iter().enumerate() {
            match event {
                Event::Start(Container::Image(..), _) => image_depth += 1,
                Event::End(Container::Image(..)) => image_depth = image_depth.saturating_sub(1),
                Event::Start(Container::Footnote { label }, _) => {
                    let label = crate::chars::fold_label(label);
                    calls.kept.insert(label.clone(), calls.bodies.len());
                    open.push(calls.bodies.len());
                    calls.bodies.push(label);
                }
                Event::End(Container::Footnote { .. }) => {
                    open.pop();
                }
                Event::FootnoteReference(label, attrs) if image_depth == 0 => {
                    calls.entries.push(Call {
                        label: crate::chars::fold_label(label),
                        authored: Authored::read(attrs),
                        body: open.last().copied(),
                        event_index,
                    });
                }
                _ => {}
            }
        }
        calls
    }

    fn is_kept(&self, call: &Call) -> bool {
        call.body.is_none_or(|body| {
            self.bodies
                .get(body)
                .is_some_and(|label| self.kept.get(label) == Some(&body))
        })
    }

    fn call_modes(&self, kept: &[bool]) -> (HashSet<String>, HashSet<String>) {
        let mut scopes: HashMap<&str, HashSet<Option<usize>>> = HashMap::new();
        for (call, keep) in self.entries.iter().zip(kept) {
            if *keep {
                scopes.entry(&call.label).or_default().insert(call.body);
            }
        }
        let mut multi = HashSet::new();
        let mut definition_only = HashSet::new();
        for (label, owners) in scopes {
            if owners.len() > 1 {
                multi.insert(label.to_owned());
                if !owners.contains(&None) {
                    definition_only.insert(label.to_owned());
                }
            }
        }
        (multi, definition_only)
    }
}

/// Choose an HTML attribute key no authored note call uses, ignoring HTML's case folding.
fn marker_key(calls: &[Call]) -> String {
    let collides = calls.iter().any(|call| {
        call.authored
            .pairs
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(CALL_MARKER))
    });
    if !collides {
        return CALL_MARKER.to_owned();
    }
    let used: HashSet<String> = calls
        .iter()
        .flat_map(|call| {
            call.authored
                .pairs
                .iter()
                .map(|(key, _)| key.to_ascii_lowercase())
        })
        .collect();
    (1..=used.len() + 1)
        .map(|index| format!("{CALL_MARKER}-{index}"))
        .find(|key| !used.contains(key))
        .unwrap_or_else(|| format!("{CALL_MARKER}-{}", used.len() + 2))
}

/// The authored attributes of each note call outside image descriptions, whose
/// calls become text, and outside definitions a later one replaced.
pub(super) fn capture(input: &str, events: &mut [Event<'_>], marker: &str) -> Option<NoteAttrs> {
    if !input.contains("[^") || !input.contains('{') {
        return None;
    }
    let calls = Calls::read(events);
    if calls.entries.iter().all(|call| call.authored.is_empty()) {
        return None;
    }
    let bodies: Vec<String> = calls
        .bodies
        .iter()
        .enumerate()
        .filter(|(index, label)| calls.kept.get(label.as_str()) == Some(index))
        .map(|(_, label)| label.clone())
        .collect();
    let kept: Vec<bool> = calls
        .entries
        .iter()
        .map(|call| calls.is_kept(call))
        .collect();
    let has_scoped_call = calls.entries.iter().any(|call| call.body.is_some());
    let (multi, definition_only) = if has_scoped_call {
        calls.call_modes(&kept)
    } else {
        (HashSet::new(), HashSet::new())
    };
    let marker_key = if has_scoped_call {
        marker_key(&calls.entries)
    } else {
        String::new()
    };
    let mut notes = NoteAttrs {
        marker_key,
        body_labels: bodies.iter().cloned().collect(),
        bodies,
        ..NoteAttrs::default()
    };
    for (call, kept) in calls.entries.into_iter().zip(kept) {
        if kept {
            notes.capture_call(
                call,
                &calls.bodies,
                events,
                marker,
                &multi,
                &definition_only,
            );
        }
    }
    if notes.by_label.is_empty() {
        return None;
    }
    Some(notes)
}

impl NoteAttrs {
    fn capture_call(
        &mut self,
        call: Call,
        bodies: &[String],
        events: &mut [Event<'_>],
        marker: &str,
        multi: &HashSet<String>,
        definition_only: &HashSet<String>,
    ) {
        if call.body.is_some() || multi.contains(&call.label) {
            let id = format!("{marker}{}", call.event_index);
            if let Some(Event::FootnoteReference(_, attrs)) = events.get_mut(call.event_index) {
                attrs.insert(
                    0,
                    (
                        AttributeKind::Pair {
                            key: self.marker_key.clone().into(),
                        },
                        id.clone().into(),
                    ),
                );
                self.marked.insert(id, call.authored.clone());
            }
        }
        if definition_only.contains(&call.label) {
            self.global
                .entry(call.label.clone())
                .or_default()
                .push(call.authored.clone());
        }
        if self.labels_seen.insert(call.label.clone()) {
            self.labels.push(call.label.clone());
        }
        let body = call.body.and_then(|index| bodies.get(index).cloned());
        self.by_label
            .entry((call.label, body))
            .or_default()
            .push(call.authored);
    }

    pub(super) fn restore(
        &self,
        tree: &mut Value,
        scopes: &[Option<String>],
        numbers: &HashMap<String, usize>,
    ) {
        let mut keys = Vec::new();
        note_keys(tree, &mut keys);
        let assignments = self.assign_bodies(tree, scopes, numbers);
        Restore {
            notes: self,
            respelled: self.respelled(&keys),
            assignments,
            next_body: 0,
            used: HashMap::new(),
            global_used: HashMap::new(),
        }
        .visit(tree, None);
    }

    fn assign_bodies(
        &self,
        tree: &Value,
        scopes: &[Option<String>],
        numbers: &HashMap<String, usize>,
    ) -> Vec<Option<String>> {
        let nodes: Vec<&Value> = tree
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|node| node.get("type").and_then(Value::as_str) == Some("footnote"))
            .collect();
        let keys: Vec<String> = nodes
            .iter()
            .filter_map(|node| node.get("key").and_then(Value::as_str))
            .map(crate::chars::fold_label)
            .collect();
        let numbered: HashMap<String, String> = numbers
            .iter()
            .filter(|(label, _)| self.body_labels.contains(*label))
            .map(|(label, number)| (number.to_string(), label.clone()))
            .collect();
        let mut assigned = scopes.to_vec();
        assigned.resize(keys.len(), None);
        let mut used: HashSet<String> = assigned.iter().flatten().cloned().collect();
        for (key, slot) in keys.iter().zip(&mut assigned) {
            if slot.is_none() {
                *slot = numbered
                    .get(key)
                    .or_else(|| self.body_labels.get(key))
                    .filter(|label| used.insert((*label).clone()))
                    .cloned();
            }
        }
        let refs = RefOwners::new(self, numbers);
        for (node, slot) in nodes.iter().zip(&mut assigned) {
            if slot.is_none() {
                *slot = refs
                    .unique_body(node)
                    .filter(|body| used.insert(body.clone()));
            }
        }
        let mut remaining = self.bodies.iter().filter(|label| !used.contains(*label));
        for (key, slot) in keys.iter().zip(&mut assigned) {
            if slot.is_none()
                && (key.bytes().all(|byte| byte.is_ascii_digit()) || self.body_labels.contains(key))
            {
                *slot = remaining.next().cloned();
            }
        }
        assigned
    }

    /// A key no label spells is a respelled label: the unmatched keys and labels pair
    /// up in the order of their first call.
    fn respelled(&self, keys: &[String]) -> HashMap<String, String> {
        let mut seen = std::collections::HashSet::new();
        let unmatched_keys = keys.iter().filter(|key| {
            seen.insert(key.as_str()) && !self.labels_seen.contains(&crate::chars::fold_label(key))
        });
        let spelled: std::collections::HashSet<String> = keys
            .iter()
            .map(|key| crate::chars::fold_label(key))
            .collect();
        let unmatched_labels = self.labels.iter().filter(|label| !spelled.contains(*label));
        unmatched_keys
            .cloned()
            .zip(unmatched_labels.cloned())
            .collect()
    }
}

fn note_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| note_keys(item, keys)),
        Value::Object(node) => {
            if node.get("type").and_then(Value::as_str) == Some("footnote_ref")
                && let Some(key) = node.get("key").and_then(Value::as_str)
            {
                keys.push(key.to_owned());
            }
            node.values().for_each(|child| note_keys(child, keys));
        }
        _ => {}
    }
}

/// A call label identifies a definition only when one retained definition owns it.
struct RefOwners {
    by_key: HashMap<String, Option<String>>,
}

impl RefOwners {
    fn new(notes: &NoteAttrs, numbers: &HashMap<String, usize>) -> Self {
        let mut refs = Self {
            by_key: HashMap::new(),
        };
        for (label, body) in notes.by_label.keys() {
            if let Some(body) = body {
                refs.record(label, body);
                if let Some(number) = numbers.get(label) {
                    refs.record(&number.to_string(), body);
                }
            }
        }
        refs
    }

    fn record(&mut self, key: &str, body: &str) {
        self.by_key
            .entry(key.to_owned())
            .and_modify(|owner| {
                if owner.as_deref() != Some(body) {
                    *owner = None;
                }
            })
            .or_insert_with(|| Some(body.to_owned()));
    }

    fn unique_body(&self, node: &Value) -> Option<String> {
        let mut found = HashSet::new();
        self.collect(node, &mut found);
        (found.len() == 1)
            .then(|| found.into_iter().next())
            .flatten()
    }

    fn collect(&self, value: &Value, found: &mut HashSet<String>) {
        match value {
            Value::Array(children) => children.iter().for_each(|child| self.collect(child, found)),
            Value::Object(node) => {
                if node.get("type").and_then(Value::as_str) == Some("footnote_ref")
                    && let Some(key) = node.get("key").and_then(Value::as_str)
                    && let Some(Some(body)) = self.by_key.get(&crate::chars::fold_label(key))
                {
                    found.insert(body.clone());
                }
                node.values().for_each(|child| self.collect(child, found));
            }
            _ => {}
        }
    }
}

/// Hands out the authored attributes of each label in call order.
struct Restore<'n> {
    notes: &'n NoteAttrs,
    respelled: HashMap<String, String>,
    assignments: Vec<Option<String>>,
    next_body: usize,
    used: HashMap<(String, Option<String>), usize>,
    global_used: HashMap<String, usize>,
}

impl Restore<'_> {
    fn visit(&mut self, value: &mut Value, body: Option<&str>) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(|item| self.visit(item, body)),
            Value::Object(node) => {
                if node.get("type").and_then(Value::as_str) == Some("footnote_ref") {
                    self.restore_note(node, body);
                }
                let own = if node.get("type").and_then(Value::as_str) == Some("footnote") {
                    let body = self.assignments.get(self.next_body).cloned().flatten();
                    self.next_body += 1;
                    body
                } else {
                    None
                };
                let scope = own.as_deref().or(body);
                node.values_mut().for_each(|child| self.visit(child, scope));
            }
            _ => {}
        }
    }

    fn next_authored(&mut self, key: &str, body: Option<&str>) -> Option<&Authored> {
        let folded = crate::chars::fold_label(key);
        let label = if self.notes.labels_seen.contains(&folded) {
            folded
        } else {
            self.respelled.get(key)?.clone()
        };
        if let Some(calls) = self.notes.global.get(&label) {
            let used = self.global_used.entry(label).or_default();
            let authored = calls.get(*used)?;
            *used += 1;
            return Some(authored);
        }
        let scope = (label, body.map(str::to_owned));
        let calls = self.notes.by_label.get(&scope)?;
        let used = self.used.entry(scope).or_default();
        let authored = calls.get(*used)?;
        *used += 1;
        Some(authored)
    }

    fn restore_note(&mut self, node: &mut Map, body: Option<&str>) {
        let Some(key) = node.get("key").and_then(Value::as_str).map(str::to_owned) else {
            return;
        };
        let marker = take_marker(node, &self.notes.marked, &self.notes.marker_key);
        let authored = if let Some(marker) = marker {
            self.notes.marked.get(&marker)
        } else {
            self.next_authored(&key, body)
        };
        let Some(authored) = authored else {
            return;
        };
        let attrs = node.get("attrs").and_then(Value::as_object);
        let has_id = attrs.is_some_and(|attrs| attrs.get("id").is_some());
        let existing = existing_pairs(attrs);
        let pairs = ordered_pairs(authored, existing);
        let id = authored.id.clone().filter(|_| !has_id);
        if pairs.is_empty() && id.is_none() {
            return;
        }
        let Some(Value::Object(attrs)) =
            node.entry_or_insert_with("attrs".into(), || Value::Object(Map::new()))
        else {
            return;
        };
        if let Some(id) = id {
            attrs.insert("id".into(), id.into());
        }
        if !pairs.is_empty() {
            let pairs = pairs
                .into_iter()
                .map(|(key, value)| Value::Array(vec![key.into(), value.into()]))
                .collect();
            attrs.insert("keyValues".into(), Value::Array(pairs));
        }
    }
}

fn take_marker(
    node: &mut Map,
    marked: &HashMap<String, Authored>,
    marker_key: &str,
) -> Option<String> {
    let attrs = node.get_mut("attrs")?.as_object_mut()?;
    let pairs = attrs.get_mut("keyValues")?.as_array_mut()?;
    let index = pairs.iter().position(|pair| {
        matches!(pair.as_array().map(Vec::as_slice),
            Some([Value::String(key), Value::String(value)])
                if key == marker_key && marked.contains_key(value.as_ref()))
    })?;
    let marker = pairs.get(index)?.as_array()?.get(1)?.as_str()?.to_owned();
    pairs.remove(index);
    if pairs.is_empty() {
        attrs.remove("keyValues");
    }
    if attrs.len() == 0 {
        node.remove("attrs");
    }
    Some(marker)
}

fn existing_pairs(attrs: Option<&Map>) -> Vec<(String, String)> {
    let Some(Value::Array(pairs)) = attrs.and_then(|attrs| attrs.get("keyValues")) else {
        return Vec::new();
    };
    pairs
        .iter()
        .filter_map(|pair| match pair.as_array().map(Vec::as_slice) {
            Some([Value::String(key), Value::String(value)]) => {
                Some((key.to_string(), value.to_string()))
            }
            _ => None,
        })
        .collect()
}

/// The authored order: generated-owned keys take the authored value, other authored
/// keys keep the imported value, and imported keys the call did not author follow.
fn ordered_pairs(authored: &Authored, existing: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut folded_marker = None;
    let mut marker_seen = false;
    for (key, value) in &authored.pairs {
        if key.eq_ignore_ascii_case(CALL_MARKER) {
            if !marker_seen {
                if key == CALL_MARKER {
                    pairs.push((CALL_MARKER.to_owned(), value.clone()));
                } else {
                    folded_marker = Some(value.clone());
                }
                marker_seen = true;
            }
        } else if GENERATED_KEYS.contains(&key.as_str()) {
            pairs.push((key.clone(), value.clone()));
        } else if let Some((_, kept)) = existing.iter().find(|(name, _)| name == key) {
            pairs.push((key.clone(), kept.clone()));
        }
    }
    if let Some(value) = folded_marker {
        pairs.push((CALL_MARKER.to_owned(), value));
    }
    for (key, value) in existing {
        if !authored.pairs.iter().any(|(name, _)| {
            *name == key || (key == CALL_MARKER && name.eq_ignore_ascii_case(CALL_MARKER))
        }) {
            pairs.push((key, value));
        }
    }
    pairs
}
