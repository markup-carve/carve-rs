//! The marks in the text of two paired leaves (C2-H-221).

use super::compare::is_text;
use super::link::Pair;
use super::{
    Diff, Error, Kind, Source, Step, Value, align, align_known, children, compare, compatible,
    kind, marker, with_inside,
};
use crate::view::JsonTree;
use finl_unicode::categories::{CharacterCategories, MajorCategory};
use serde_json::json;
use std::borrow::Cow;

/// The inline nodes whose tags do not depend on their content.
const TAGS: [&str; 12] = [
    "emphasis",
    "strong",
    "underline",
    "strike",
    "highlight",
    "superscript",
    "subscript",
    "insert",
    "delete",
    "small_caps",
    "span",
    "link",
];

/// Whether the profile left two texts side by side, which read as one.
fn has_joints<T: JsonTree>(nodes: &[&T]) -> bool {
    nodes
        .windows(2)
        .any(|pair| pair.iter().all(|node| is_text(*node)))
}

fn joined<'a>(nodes: &[&'a Value]) -> Vec<Cow<'a, Value>> {
    let mut out = Vec::new();
    for run in nodes.chunk_by(|a, b| is_text(*a) && is_text(*b)) {
        out.push(match run {
            [one] => Cow::Borrowed(*one),
            texts => {
                let value: String = texts.iter().filter_map(|t| t["value"].as_str()).collect();
                Cow::Owned(json!({ "type": "text", "value": value }))
            }
        });
    }
    out
}

fn unchanged(steps: &[Step<'_>]) -> bool {
    steps.iter().all(|step| step.kind == Kind::Same)
}

/// A qualified extension has a renderer or a fallback, which may read the content.
fn has_fixed_tags<T: JsonTree>(node: &T) -> bool {
    let text = |key| node.field(key).and_then(T::string);
    text("type").is_some_and(|kind| {
        TAGS.contains(&kind)
            || kind == "inline_extension" && text("name").is_some_and(|name| !name.contains('.'))
    })
}

fn refs<'a, T: ToOwned>(nodes: &'a [Cow<'_, T>]) -> impl Iterator<Item = &'a T> {
    nodes.iter().map(AsRef::as_ref)
}

impl Diff<'_> {
    fn text(&self, source: Source, value: &str) -> Result<String, Error> {
        if value.is_empty() {
            return Ok(String::new());
        }
        self.inline_fragment(source, &json!({ "type": "text", "value": value }))
    }

    fn text_diff(&self, a: &str, b: &str) -> Result<String, Error> {
        let token = |value| json!({ "type": "text", "value": value });
        let old = tokens(a).into_iter().map(token).collect::<Vec<_>>();
        let next = tokens(b).into_iter().map(token).collect::<Vec<_>>();
        let mut out = String::new();
        for run in align(&old, &next, None)
            .chunk_by(|x, y| (x.kind == Kind::Same) == (y.kind == Kind::Same))
        {
            let side = |found: fn(&Step<'_>) -> Option<String>| -> String {
                run.iter().filter_map(found).collect()
            };
            let next = side(|step| step.next?["value"].as_str().map(str::to_string));
            let next = self.text(Source::Next, &next)?;
            if run.first().is_some_and(|step| step.kind == Kind::Same) {
                out.push_str(&next);
                continue;
            }
            let old = side(|step| step.old?["value"].as_str().map(str::to_string));
            out.push_str(&marker(Kind::Old, &self.text(Source::Deleted, &old)?));
            out.push_str(&marker(Kind::New, &next));
        }
        Ok(out)
    }

    /// Under a profile adjacent texts read as one, so what the profile left out between them is no change. They are
    /// joined between two equal nodes only, which keep their place.
    pub(super) fn inlines(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let steps = align_known(old, next, Some(compatible), &self.fingerprints.borrow());
        let (old, next): (Vec<_>, Vec<_>) = (old.iter().collect(), next.iter().collect());
        if self.next_side.hidden.is_none()
            || unchanged(&steps)
            || !(has_joints(&old) || has_joints(&next))
        {
            return self.inline_steps(&steps);
        }
        let (old, next) = (joined(&old), joined(&next));
        let known = self.fingerprints.borrow();
        let whole = align_known(refs(&old), refs(&next), Some(compatible), &known);
        drop(known);
        if unchanged(&whole) {
            return self.inline_steps(&whole);
        }
        let mut out = String::new();
        for run in steps.chunk_by(|x, y| x.kind != Kind::Same && y.kind != Kind::Same) {
            out.push_str(&self.inline_gap(run)?);
        }
        Ok(out)
    }

    fn inline_gap(&self, steps: &[Step<'_>]) -> Result<String, Error> {
        let old: Vec<_> = steps.iter().filter_map(|step| step.old).collect();
        let next: Vec<_> = steps.iter().filter_map(|step| step.next).collect();
        if unchanged(steps) || !(has_joints(&old) || has_joints(&next)) {
            return self.inline_steps(steps);
        }
        let (old, next) = (joined(&old), joined(&next));
        let known = self.fingerprints.borrow();
        let steps = align_known(refs(&old), refs(&next), Some(compatible), &known);
        drop(known);
        self.inline_steps(&steps)
    }

    fn inline_steps(&self, steps: &[Step<'_>]) -> Result<String, Error> {
        let mut out = String::new();
        for step in steps {
            out.push_str(&match (step.kind, step.old, step.next) {
                (Kind::Old, Some(old), _) => self.marked_inline(Kind::Old, old)?,
                (Kind::New, _, Some(next)) => self.marked_inline(Kind::New, next)?,
                (Kind::Same, ..) => self.same_inline(*step)?,
                (Kind::Pair, Some(old), Some(next)) => self.paired_inline(Pair { old, next })?,
                _ => String::new(),
            });
        }
        Ok(out)
    }

    /// The render of the new node for its opening and closing tag. A plain wrapper stands around a text there: the whole
    /// content again at each level would cost the square of the nesting.
    pub(super) fn shell(&self, pair: Pair<'_>) -> Result<String, Error> {
        let node = pair.next;
        let Some(fields) = node.as_object().filter(|_| has_fixed_tags(node)) else {
            return self.inline_fragment(Source::Next, node);
        };
        let mut shell = serde_json::Map::new();
        for (key, value) in fields.iter().filter(|(key, _)| *key != "children") {
            shell.insert(key.clone(), value.clone());
        }
        shell.insert("children".into(), json!([{ "type": "text", "value": "x" }]));
        self.inline_fragment(Source::Next, &shell.into())
    }

    fn paired_inline(&self, pair: Pair<'_>) -> Result<String, Error> {
        if kind(pair.old) == "text" || !self.fingerprints.borrow().is_empty() {
            return self.inline_pair(pair);
        }
        self.fingerprints
            .replace(compare::fingerprints([pair.old, pair.next]));
        let html = self.inline_pair(pair);
        self.fingerprints.take();
        html
    }

    fn inline_pair(&self, pair: Pair<'_>) -> Result<String, Error> {
        let Pair { old: a, next: b } = pair;
        if kind(a) == "text" {
            return self.text_diff(
                a["value"].as_str().unwrap_or(""),
                b["value"].as_str().unwrap_or(""),
            );
        }
        // Its body stands in the endnotes; its place writes a note mark alone.
        if kind(a) == "inline_footnote" && kind(b) == "inline_footnote" {
            return self.same_inline(Step {
                kind: Kind::Same,
                old: Some(a),
                next: Some(b),
            });
        }
        if a.get("children").is_none() || b.get("children").is_none() {
            return self.replaced_inline(pair);
        }
        if kind(b) == "link" {
            return self.paired_link(pair);
        }
        let after = self.shell(pair)?;
        Ok(with_inside(
            &after,
            &self.inlines(children(a), children(b))?,
        ))
    }
}

fn token_class(ch: char) -> u8 {
    if matches!(
        ch.get_major_category(),
        MajorCategory::L | MajorCategory::N | MajorCategory::M
    ) {
        0
    } else if ch.is_whitespace() {
        1
    } else if ch.get_major_category() == MajorCategory::P {
        2
    } else {
        3
    }
}

fn tokens(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for ch in input.chars() {
        let class = token_class(ch);
        if last == Some(class) {
            out.last_mut().expect("last exists").push(ch);
        } else {
            out.push(ch.to_string());
        }
        last = Some(class);
    }
    out
}
