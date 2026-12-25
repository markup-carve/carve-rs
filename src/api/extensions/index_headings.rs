//! C2-I-084: the destinations of the references of index entries that only a heading resolves.

use super::apparatus as app;
use crate::Arena;
use crate::html::esc;
use crate::resolve::{folded_label, heading_key_plain};
use serde::{Deserialize, Deserializer};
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
        let mut found = Found::default();
        let mut body = Part::default();
        found.collect(&mut body, doc, Place::default());
        let by_text = found.fallbacks(body);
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

/// Where a node stands.
#[derive(Clone, Copy, Default)]
struct Place {
    /// The file: 0 is the document.
    file: usize,
    /// In an extension, which writes its slots or its fallback.
    held: bool,
}

/// The headings of the body or of one note by their folded text, and the footnote marks beside them.
#[derive(Default)]
struct Part {
    headings: BTreeMap<String, Choice>,
    /// The key and the file of each mark.
    marks: Vec<(String, usize)>,
    /// The keys of marks that may be copied into another file, as an index entry is.
    copied: BTreeSet<String>,
}

impl Part {
    fn mark(&mut self, key: Option<&str>, place: Place) {
        let Some(key) = key else {
            return;
        };
        self.marks.push((key.to_string(), place.file));
        if place.held {
            self.copied.insert(key.to_string());
        }
    }

    fn heading(&mut self, text: String, read: &Read<'_>, place: Place) {
        if let Some(id) = read.attrs.id.or(read.generated_id)
            && !text.is_empty()
        {
            self.add(text, id.to_string(), !place.held);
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
    /// The including file of each file behind the document.
    outer: Vec<usize>,
    /// The first note of each key in each file.
    notes: BTreeMap<(String, usize), Part>,
    snippets: bool,
}

impl Found {
    /// Visits the nodes below `node`.
    fn collect(&mut self, part: &mut Part, node: &mut Value, place: Place) {
        app::walk(node, &mut |inside| {
            match app::ty(inside) {
                "snippet_definition" => self.snippets = true,
                "footnote" => {
                    let mut own = Part::default();
                    self.collect(
                        &mut own,
                        inside,
                        Place {
                            held: false,
                            ..place
                        },
                    );
                    let key = Read::of(&*inside).key.unwrap_or_default().to_string();
                    self.notes.entry((key, place.file)).or_insert(own);
                }
                "include" => {
                    self.outer.push(place.file);
                    let file = self.outer.len();
                    self.collect(part, inside, Place { file, ..place });
                }
                "block_extension" | "inline_extension" | "leaf_extension" => {
                    // The walk leaves a fallback out, so each field stands in for the children.
                    for field in ["children", "slots", "fallback"] {
                        if let Some(held) = inside.get_mut(field) {
                            let mut holder = json!({"children": held.take()});
                            self.collect(
                                part,
                                &mut holder,
                                Place {
                                    held: true,
                                    ..place
                                },
                            );
                            if let Some(back) = holder.get_mut("children") {
                                *held = back.take();
                            }
                        }
                    }
                }
                "footnote_ref" => part.mark(Read::of(&*inside).key, place),
                "heading" => {
                    let text = folded_label(&app::plain(app::children(inside)));
                    part.heading(text, &Read::of(&*inside), place);
                    return true;
                }
                _ => return true,
            }
            false
        });
    }

    /// The headings of the body and of the used notes, any of which may come first.
    fn fallbacks(mut self, mut body: Part) -> BTreeMap<String, Rc<Fallback>> {
        let mut pending = self.named(&mut body);
        while let Some(place) = pending.pop() {
            // The note stays, so that a later mark of its key does not reach an outer file.
            let mut note = self
                .notes
                .get_mut(&place)
                .map(std::mem::take)
                .unwrap_or_default();
            pending.extend(self.named(&mut note));
            for (text, choice) in note.headings {
                body.add(text, choice.id, false);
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

    /// The notes that the marks of `part` name.
    fn named(&self, part: &mut Part) -> Vec<(String, usize)> {
        let mut named = Vec::new();
        for (key, mut file) in std::mem::take(&mut part.marks) {
            // C2-N-092: a snippet copy reads the file of its definition.
            if self.snippets {
                part.copied.insert(key.clone());
            }
            // C2-N-055: the file of the mark, then each file around it.
            while file > 0 && !self.notes.contains_key(&(key.clone(), file)) {
                file = self.outer.get(file - 1).copied().unwrap_or_default();
            }
            named.push((key, file));
        }
        for key in &part.copied {
            let same = (key.clone(), 0)..=(key.clone(), usize::MAX);
            named.extend(self.notes.range(same).map(|(place, _)| place.clone()));
        }
        named
    }
}

fn attribute_len(value: &str) -> usize {
    let mut out = String::new();
    esc::attr(value, &mut out);
    out.len()
}

/// The fields of a heading, a note or a footnote mark that decide what a reference resolves to.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Read<'a> {
    #[serde(default, borrow)]
    attrs: ReadAttrs<'a>,
    generated_id: Option<&'a str>,
    key: Option<&'a str>,
}

impl<'a> Read<'a> {
    fn of(node: impl Deserializer<'a>) -> Self {
        Self::deserialize(node).unwrap_or_default()
    }
}

#[derive(Default, Deserialize)]
struct ReadAttrs<'a> {
    id: Option<&'a str>,
}
