//! What two nodes compare as (C2-A-161, C2-H-220), and anchored steps whose renders still differ:
//! a reference link whose definition changed stays the same only while its renders agree.

use super::{Diff, Error, Kind, Step, Value, inert, kind, marker};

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
    normalized(a, Compared::Resolved) != normalized(b, Compared::Resolved)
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
        let unchanged = !(self.definitions_changed || results_differ(old, next))
            || same_rendered(&render(Source::LiveOld, old)?, &render(Source::Next, next)?);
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
