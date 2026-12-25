//! C2-I-084: the destinations of the references of index entries that only a heading resolves.

use super::apparatus as app;
use crate::Arena;
use crate::html::esc;
use crate::resolve::{folded_label, heading_key_plain};
use serde::Deserialize;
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
        let mut notes = Vec::new();
        app::walk(doc, &mut |node| {
            let is_note = app::ty(node) == "footnote";
            if is_note {
                notes.push(node.clone());
            }
            !is_note
        });
        let mut found = Found::default();
        found.body.collect(doc, true);
        for mut note in notes {
            let mut own = Part::default();
            own.collect(&mut note, true);
            let key = Read::deserialize(&note).ok().and_then(|note| note.key);
            let same = found.notes.entry(key.unwrap_or_default().to_string());
            same.or_default().push(own);
        }
        let by_text = found.fallbacks();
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
                "footnote_ref" => {
                    let mark = Read::deserialize(&*inside).ok().and_then(|mark| mark.key);
                    self.marks.extend(mark.map(str::to_string));
                }
                "heading" => {
                    let text = folded_label(&app::plain(app::children(inside)));
                    let read = Read::deserialize(&*inside).ok();
                    let id = read.and_then(|heading| heading.attrs.id.or(heading.generated_id));
                    if let Some(id) = id.filter(|_| !text.is_empty()) {
                        self.add(text, id.to_string(), certain);
                    }
                }
                "block_extension" | "inline_extension" | "leaf_extension" => {
                    for field in ["children", "slots", "fallback"] {
                        // The walk leaves a fallback out, so each field stands in for the children.
                        let Some(held) = inside.get_mut(field).map(|held| held.take()) else {
                            continue;
                        };
                        let mut holder = json!({"children": held});
                        self.collect(&mut holder, false);
                        inside[field] = holder["children"].take();
                    }
                    return false;
                }
                _ => {}
            }
            true
        });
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

fn attribute_len(value: &str) -> usize {
    let mut out = String::new();
    esc::attr(value, &mut out);
    out.len()
}

/// The fields of a heading or a footnote mark that decide what a reference resolves to.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Read<'a> {
    #[serde(default, borrow)]
    attrs: ReadAttrs<'a>,
    generated_id: Option<&'a str>,
    key: Option<&'a str>,
}

#[derive(Default, Deserialize)]
struct ReadAttrs<'a> {
    id: Option<&'a str>,
}
