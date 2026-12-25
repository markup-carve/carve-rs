//! C2-I-084: the destinations of the references of index entries that only a heading resolves.

use super::apparatus as app;
use crate::Arena;
use crate::html::esc;
use crate::resolve::{folded_label, heading_key_plain};
use serde_json::{Value, json};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The heading that a reference falls back to.
pub(super) struct Fallback {
    pub(super) url: String,
    /// False where the final render decides which heading wins or whether one does.
    pub(super) certain: bool,
}

/// What each key that names a heading resolves to. A heading belongs to every file, and the keys of one heading share
/// its destination.
#[derive(Default)]
pub(super) struct IndexHeadings {
    fallbacks: BTreeMap<String, Rc<Fallback>>,
}

impl IndexHeadings {
    /// Looks up the `keys`; without one the headings are not read.
    pub(super) fn read(doc: &mut Value, keys: BTreeSet<String>) -> Self {
        if keys.is_empty() {
            return Self::default();
        }
        let by_text = Found::read(doc).fallbacks();
        if by_text.is_empty() {
            return Self::default();
        }
        let arena = Arena::new();
        let fallbacks = keys.into_iter().filter_map(|key| {
            let found = by_text.get(&heading_key_plain(&key, &arena))?;
            Some((key, Rc::clone(found)))
        });
        Self {
            fallbacks: fallbacks.collect(),
        }
    }

    pub(super) fn fallback(&self, key: &str) -> Option<&Fallback> {
        self.fallbacks.get(key).map(AsRef::as_ref)
    }
}

/// The heading that a text may resolve to.
struct Choice {
    /// The id that writes the most bytes, and those bytes.
    id: String,
    bytes: usize,
    /// It is the only choice.
    certain: bool,
    /// No certain heading has ended the choice yet.
    open: bool,
}

/// The headings of the body or of the notes of one key by their folded text, and the footnote keys named beside them.
#[derive(Default)]
struct Part {
    headings: BTreeMap<String, Choice>,
    marks: Vec<String>,
}

impl Part {
    /// Visits the nodes below `node`. `certain` is false in an extension, which writes its slots or its fallback.
    fn collect(&mut self, node: &mut Value, certain: bool) {
        app::walk(node, &mut |inside| {
            match app::ty(inside) {
                "footnote" | "snippet_definition" => return false,
                "footnote_ref" => self.marks.extend(key_of(inside)),
                "heading" => {
                    if let Some((text, id)) = target(inside) {
                        self.add(text, id, certain);
                    }
                }
                "block_extension" | "inline_extension" | "leaf_extension" => {
                    self.collect_extension(inside);
                    return false;
                }
                _ => {}
            }
            true
        });
    }

    /// The walk leaves a fallback out.
    fn collect_extension(&mut self, node: &mut Value) {
        for field in ["children", "slots", "fallback"] {
            let Some(held) = node.get_mut(field) else {
                continue;
            };
            let mut holder = json!({"children": held.take()});
            self.collect(&mut holder, false);
            if let (Some(held), Some(back)) = (node.get_mut(field), holder.get_mut("children")) {
                *held = back.take();
            }
        }
    }

    fn add(&mut self, text: String, id: String, certain: bool) {
        let bytes = attribute_len(&id);
        match self.headings.entry(text) {
            Entry::Vacant(entry) => {
                entry.insert(Choice {
                    id,
                    bytes,
                    certain,
                    open: !certain,
                });
            }
            Entry::Occupied(mut entry) if entry.get().open => {
                let known = entry.get_mut();
                known.open = !certain;
                if bytes > known.bytes {
                    (known.id, known.bytes) = (id, bytes);
                }
            }
            Entry::Occupied(_) => {}
        }
    }
}

#[derive(Default)]
struct Found {
    body: Part,
    /// The notes of each key: more than one where files or duplicates share it.
    notes: BTreeMap<String, Vec<Part>>,
}

impl Found {
    fn read(doc: &mut Value) -> Self {
        let mut found = Self::default();
        let mut notes = Vec::new();
        app::walk(doc, &mut |node| {
            let is_note = app::ty(node) == "footnote";
            if is_note {
                notes.push(node.clone());
            }
            !is_note
        });
        found.body.collect(doc, true);
        for mut note in notes {
            let mut own = Part::default();
            own.collect(&mut note, true);
            let key = key_of(&note).unwrap_or_default();
            found.notes.entry(key).or_default().push(own);
        }
        found
    }

    /// Adds the headings of the used notes, any of which may come first.
    fn fallbacks(self) -> BTreeMap<String, Rc<Fallback>> {
        let Self {
            mut body,
            mut notes,
        } = self;
        let mut pending = std::mem::take(&mut body.marks);
        while let Some(key) = pending.pop() {
            for note in notes.remove(&key).unwrap_or_default() {
                pending.extend(note.marks);
                for (text, choice) in note.headings {
                    body.add(text, choice.id, false);
                }
            }
        }
        let shared = body.headings.into_iter().map(|(text, choice)| {
            let fallback = Fallback {
                url: format!("#{}", choice.id),
                certain: choice.certain,
            };
            (text, Rc::new(fallback))
        });
        shared.collect()
    }
}

fn key_of(node: &Value) -> Option<String> {
    Some(node.get("key")?.as_str()?.to_string())
}

fn attribute_len(value: &str) -> usize {
    let mut out = String::new();
    esc::attr(value, &mut out);
    out.len()
}

/// The folded text and the id of a heading that a reference can name.
fn target(node: &Value) -> Option<(String, String)> {
    if app::ty(node) != "heading" {
        return None;
    }
    let authored = node.pointer("/attrs/id");
    let id = authored.or_else(|| node.get("generatedId"))?.as_str()?;
    let text = folded_label(&app::plain(app::children(node)));
    (!text.is_empty()).then(|| (text, id.to_string()))
}
