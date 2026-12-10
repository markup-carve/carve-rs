//! What two nodes compare as (C2-A-161, C2-H-220), and anchored steps whose renders still differ:
//! a reference link whose definition changed stays the same only while its renders agree.

use super::{Diff, Error, Kind, Step, Value, children, inert, kind, marker};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// What [`normalized`] compares of a node.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Compared {
    /// C2-A-161: the authored fields.
    Authored,
    /// The authored fields without child lists and text values (C2-H-220 pairing).
    Shape,
    /// The authored fields and the result fields.
    Resolved,
}

pub(super) fn normalized(value: &Value, compared: Compared) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.iter().map(|x| normalized(x, compared)).collect())
        }
        Value::Object(map) => {
            let node = crate::view::V::from(value);
            let results = crate::write::node::result_fields(node);
            let mut out = serde_json::Map::new();
            for (key, part) in map {
                // C2-A-161: a result field, such as a reference link's destination, makes no change.
                if matches!(
                    key.as_str(),
                    "pos" | "segments" | "srcByteLength" | "generatedId"
                ) || compared != Compared::Resolved
                    && crate::write::node::skipped_in(node, results, key, false)
                {
                    continue;
                }
                let compatible = compared == Compared::Shape;
                if compatible
                    && matches!(
                        key.as_str(),
                        "children" | "fallback" | "title" | "short" | "prefix" | "suffix"
                    )
                {
                    continue;
                }
                if compatible && key == "value" && kind(value) == "text" {
                    continue;
                }
                out.insert(key.clone(), normalized(part, compared));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

pub(super) fn equal(a: &Value, b: &Value) -> bool {
    normalized(a, Compared::Authored) == normalized(b, Compared::Authored)
}

pub(super) fn compatible(a: &Value, b: &Value) -> bool {
    kind(a) == kind(b) && normalized(a, Compared::Shape) == normalized(b, Compared::Shape)
}

/// The definitions of one side, by type and key.
fn definitions(base: &Value) -> HashMap<(&str, &str), Value> {
    children(base)
        .iter()
        .map(|node| {
            let key = node.get("key").and_then(Value::as_str).unwrap_or("");
            ((kind(node), key), normalized(node, Compared::Resolved))
        })
        .collect()
}

/// The definitions that differ between the two sides, by key; `None` when a definition that
/// applies without a key, such as an abbreviation, differs.
pub(super) struct ChangedDefinitions(Option<HashSet<String>>);

impl ChangedDefinitions {
    pub(super) fn between(old_base: &Value, next_base: &Value) -> Self {
        let (old, next) = (definitions(old_base), definitions(next_base));
        let mut keys = HashSet::new();
        for &(ty, key) in old.keys().chain(next.keys()) {
            if old.get(&(ty, key)) == next.get(&(ty, key)) {
                continue;
            }
            if !matches!(ty, "link_reference_definition" | "footnote") {
                return Self(None);
            }
            keys.insert(key.to_string());
        }
        Self(Some(keys))
    }

    /// Whether an anchored pair may render differently through a changed definition.
    fn used_by(&self, old: &Value, next: &Value) -> bool {
        self.0
            .as_ref()
            .is_none_or(|keys| !keys.is_empty() && (names_key(old, keys) || names_key(next, keys)))
    }
}

fn names_key(node: &Value, keys: &HashSet<String>) -> bool {
    match node {
        Value::Array(items) => items.iter().any(|item| names_key(item, keys)),
        Value::Object(map) => {
            map.get("key")
                .and_then(Value::as_str)
                .is_some_and(|key| keys.contains(key))
                || map.values().any(|value| names_key(value, keys))
        }
        _ => false,
    }
}

/// The `number` of each note reference below `node`, in document order; the content of an inline
/// note renders in the note list, not in place.
fn note_numbers(node: &Value, numbers: &mut Vec<i64>) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| note_numbers(item, numbers)),
        Value::Object(map) => {
            if matches!(kind(node), "footnote_ref" | "inline_footnote") {
                numbers.extend(map.get("number").and_then(Value::as_i64));
                return;
            }
            map.values().for_each(|value| note_numbers(value, numbers));
        }
        _ => {}
    }
}

/// A fragment numbers its note references from 1; each takes the number it has in the document
/// of `node` instead.
pub(super) fn number_notes(node: &Value, html: String) -> String {
    static NOTE_REF: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r##"<a ([^>]*?)href="#fn(\d+)"([^>]*\brole="doc-noteref"[^>]*)><sup>(\d+)</sup></a>"##,
        )
        .expect("fixed note reference regex")
    });
    let mut numbers = Vec::new();
    note_numbers(node, &mut numbers);
    if numbers.is_empty() {
        return html;
    }
    let mut at = 0;
    NOTE_REF
        .replace_all(&html, |caps: &regex::Captures<'_>| {
            let number = numbers.get(at);
            at += 1;
            match number {
                Some(n) if caps[2] == caps[4] => format!(
                    r##"<a {}href="#fn{n}"{}><sup>{n}</sup></a>"##,
                    &caps[1], &caps[3]
                ),
                _ => caps[0].to_string(),
            }
        })
        .into_owned()
}

/// The tree a fragment renders from: the after tree, the old tree as render writes it, or the old
/// tree as a deleted region.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Next,
    LiveOld,
    Deleted,
}

/// Whether two nodes differ in a result field, which C2-A-161 does not compare.
pub(super) fn results_differ(a: &Value, b: &Value) -> bool {
    !resolved_equal(a, b)
}

/// Compare resolved fields without rebuilding both subtrees for every anchored step.
fn resolved_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(x, y)| resolved_equal(x, y))
        }
        (Value::Object(left), Value::Object(right)) => {
            let kept =
                |key: &str| !matches!(key, "pos" | "segments" | "srcByteLength" | "generatedId");
            left.keys().filter(|key| kept(key)).count()
                == right.keys().filter(|key| kept(key)).count()
                && left
                    .iter()
                    .filter(|(key, _)| kept(key))
                    .all(|(key, value)| {
                        right
                            .get(key)
                            .is_some_and(|other| resolved_equal(value, other))
                    })
        }
        _ => a == b,
    }
}

fn same_rendered(before: &str, after: &str) -> bool {
    inert(before) == inert(after)
}

impl Diff<'_> {
    pub(super) fn source_fragment(&self, source: Source, node: &Value) -> Result<String, Error> {
        let doc = if source == Source::Next {
            self.next
        } else {
            self.old
        };
        self.fragment(doc, node, source == Source::Deleted)
    }

    /// `step` as a pair when it is anchored but `render` writes its two sides differently.
    pub(super) fn settled<'s>(
        &self,
        step: Step<'s>,
        render: impl Fn(Source, &Value) -> Result<String, Error>,
    ) -> Result<Step<'s>, Error> {
        let (Kind::Same, Some(old), Some(next)) = (step.kind, step.old, step.next) else {
            return Ok(step);
        };
        let unchanged = !(results_differ(old, next) || self.changed.used_by(old, next))
            || same_rendered(
                &number_notes(old, render(Source::LiveOld, old)?),
                &number_notes(next, render(Source::Next, next)?),
            );
        Ok(if unchanged {
            step
        } else {
            Step {
                kind: Kind::Pair,
                ..step
            }
        })
    }

    /// An anchored inline: the after side, or the whole inline replaced when its render changed.
    pub(super) fn same_inline(&self, step: Step<'_>) -> Result<String, Error> {
        let inline = |source: Source, node: &Value| {
            let doc = if source == Source::Next {
                self.next
            } else {
                self.old
            };
            self.inline_fragment(doc, node, source == Source::Deleted)
        };
        let (Some(old), Some(next)) = (step.old, step.next) else {
            return Ok(String::new());
        };
        if self.settled(step, inline)?.kind == Kind::Same {
            return inline(Source::Next, next);
        }
        Ok(format!(
            "{}{}",
            marker(Kind::Old, &inline(Source::Deleted, old)?),
            marker(Kind::New, &inline(Source::Next, next)?)
        ))
    }
}
