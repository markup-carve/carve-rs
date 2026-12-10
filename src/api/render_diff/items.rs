//! List items and descriptions in render's layout (C2-H-219, C2-H-220).

use super::layout::indent_html;
use super::{
    Diff, Kind, Source, Step, align, block_marker, children, compatible, inside, kind, marker,
    replace_text_element, with_inside,
};
use crate::api::Error;
use serde_json::{Value, json};
use std::sync::LazyLock;

#[allow(clippy::expect_used)]
fn fixed(pattern: &str) -> regex::Regex {
    regex::Regex::new(pattern).expect("fixed regex")
}

static ITEM_OPEN: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"^<(li|dd)\b[^>]*>"));
static CONTROL: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"^<input\b[^>]*>"));
static LEAD_PARAGRAPH: LazyLock<regex::Regex> =
    LazyLock::new(|| fixed(r"(?s)^(<p\b[^>]*>)(.*?)</p>(?:\n|$)"));
static PARAGRAPH_OPEN: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"^<p[\s>]"));
static PARAGRAPH_TAG: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"^(<p\b[^>]*>)"));
static ANY_PARAGRAPH: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"<p[\s>]"));
static TASK_HEAD: LazyLock<regex::Regex> =
    LazyLock::new(|| fixed(r"^<li\b[^>]*>(?:<input\b[^>]*>)?\s*(<p\b[^>]*>)?"));
static ITEM_HEAD: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"^<li\b[^>]*>\s*(<p\b[^>]*>)?"));
static TERM: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"(?s)<dt\b[^>]*>.*?</dt>"));
static DESCRIPTION: LazyLock<regex::Regex> = LazyLock::new(|| fixed(r"(?s)<dd\b[^>]*>.*?</dd>"));

/// An item or description: its opening tag, the task checkbox right after it, and what follows.
struct Opening<'h> {
    open: &'h str,
    tag: &'h str,
    control: Option<&'h str>,
    lead: &'h str,
}

impl<'h> Opening<'h> {
    /// Only a task item opens with a checkbox; raw HTML in an ordinary item is content (DR-036).
    fn read(html: &'h str, task: bool) -> Option<Self> {
        let found = ITEM_OPEN.captures(html)?;
        let open = found.get(0)?.as_str();
        let tag = found.get(1)?.as_str();
        let control = task
            .then(|| CONTROL.find(&html[open.len()..]).map(|m| m.as_str()))
            .flatten();
        let rest = &html[open.len() + control.map_or(0, str::len)..];
        Some(Self {
            open,
            tag,
            control,
            lead: rest.strip_prefix(' ').unwrap_or(rest),
        })
    }

    /// Whether render writes the first paragraph on the opening line.
    fn lead_on_line(&self, first: Option<&Value>) -> bool {
        first.is_some_and(|node| kind(node) == "paragraph")
            && !self.lead.is_empty()
            && !self.lead.starts_with('\n')
    }

    fn close(&self, first: &str, rest: &str) -> String {
        let body = if rest.is_empty() {
            String::new()
        } else {
            format!("\n{}\n", indent_html(rest, 1))
        };
        format!("{}{first}{body}</{}>", self.open, self.tag)
    }
}

struct LeadLine {
    open: String,
    text: String,
    kept: String,
}

/// `list` holding `item` alone; cloning the whole list per item would make a long list quadratic.
fn only_child(list: &Value, item: &Value) -> Value {
    let Some(fields) = list.as_object() else {
        return json!({ "children": [item] });
    };
    let one = fields
        .iter()
        .map(|(key, value)| {
            let value = if key == "children" {
                json!([item])
            } else {
                value.clone()
            };
            (key.clone(), value)
        })
        .collect();
    Value::Object(one)
}

fn item_text(node: &Value) -> Option<&[Value]> {
    let first = children(node).first()?;
    (kind(first) == "paragraph").then(|| children(first))
}

fn definition_inlines(node: &Value) -> Option<&[Value]> {
    match kind(node) {
        "definition_term" => Some(children(node)),
        "definition_description" => match children(node) {
            [only] if kind(only) == "paragraph" => Some(children(only)),
            _ => None,
        },
        _ => None,
    }
}

fn is_task(item: &Value) -> bool {
    item.get("task").is_some_and(|task| !task.is_null())
}

fn replace_item_text(html: &str, body: &str, task: bool) -> String {
    let head = if task { &TASK_HEAD } else { &ITEM_HEAD };
    let Some(head) = head.captures(html) else {
        return replace_text_element(html, body);
    };
    let start = head.get(0).map_or(0, |m| m.end());
    let end = if head.get(1).is_some() {
        html[start..].find("</p>").map(|at| start + at)
    } else {
        html.rfind("</li>")
    };
    match end {
        Some(end) if end >= start => format!("{}{body}{}", &html[..start], &html[end..]),
        _ => html.to_string(),
    }
}

fn marked_whole(html: &str, kind: Kind) -> String {
    with_inside(html, &marker(kind, inside(html)))
}

impl Diff<'_> {
    /// Runs `body` with headings rendered without a section wrapper, as below the document level.
    fn with_inner<T>(&self, body: impl FnOnce() -> T) -> T {
        self.nested.set(self.nested.get() + 1);
        let out = body();
        self.nested.set(self.nested.get() - 1);
        out
    }

    fn list_item(&self, list: &Value, item: &Value, source: Source) -> Result<String, Error> {
        let one = only_child(list, item);
        let mut html = self.source_fragment(source, &one)?;
        if source == Source::Deleted {
            html = self.old_tasks.restore(item, html);
        }
        let (Some(start), Some(end)) = (html.find("<li"), html.rfind("</li>")) else {
            return Ok(String::new());
        };
        // The item is kept relative to its own `<li>` column; `list` places it.
        Ok(indent_html(&html[start..end + 5], -1))
    }

    pub(super) fn list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let (Some(first), Some(last)) = (html.find("<li"), html.rfind("</li>")) else {
            return Ok(html);
        };
        let ordered = b.pointer("/marker/kind").and_then(Value::as_str) == Some("ordered");
        let start = b
            .pointer("/marker/start")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        let mut items = Vec::new();
        let mut live_index = 0i64;
        let mut removed = false;
        for step in align(children(a), children(b), Some(compatible)) {
            let has_next = step.next.is_some();
            if step.kind == Kind::Old {
                removed = true;
            }
            let mut item = self.list_item_step(a, b, step)?;
            if has_next {
                if removed && ordered {
                    item = set_li_value(&item, start + live_index);
                }
                live_index += 1;
            }
            items.push(indent_html(&item, 1));
        }
        let line = html[..first].rfind('\n').map_or(0, |n| n + 1);
        Ok(format!(
            "{}{}{}",
            &html[..line],
            items.join("\n"),
            &html[last + 5..]
        ))
    }

    fn list_item_step(&self, a: &Value, b: &Value, step: Step<'_>) -> Result<String, Error> {
        let step = self.settled(step, |source, item| {
            self.list_item(if source == Source::Next { b } else { a }, item, source)
        })?;
        match (step.kind, step.old, step.next) {
            (Kind::Old, Some(old), _) => {
                let html = self.list_item(a, old, Source::Deleted)?;
                self.marked_blocks(Kind::Old, children(old), is_task(old), &html)
            }
            (Kind::New, _, Some(next)) => {
                let html = self.list_item(b, next, Source::Next)?;
                self.marked_blocks(Kind::New, children(next), is_task(next), &html)
            }
            (Kind::Same, _, Some(next)) => self.list_item(b, next, Source::Next),
            (Kind::Pair, Some(old), Some(next)) => {
                let html = self.list_item(b, next, Source::Next)?;
                match (item_text(old), item_text(next)) {
                    (Some(left), Some(right))
                        if children(old).len() == 1 && children(next).len() == 1 =>
                    {
                        Ok(replace_item_text(
                            &html,
                            &self.inlines(left, right)?,
                            is_task(next),
                        ))
                    }
                    _ => self.nested_blocks(children(old), children(next), is_task(next), &html),
                }
            }
            _ => Ok(String::new()),
        }
    }

    /// The blocks of an item or description as render lays them out: the first paragraph on the
    /// opening line when render puts it there, the other blocks one step in, the closing tag on its own line.
    fn nested_blocks(
        &self,
        a: &[Value],
        b: &[Value],
        task: bool,
        next_html: &str,
    ) -> Result<String, Error> {
        let Some(opening) = Opening::read(next_html, task) else {
            return Ok(next_html.to_string());
        };
        let (mut first, mut rest) = self.with_inner(|| {
            if opening.lead_on_line(b.first()) {
                self.lifted_lead(a, b, PARAGRAPH_OPEN.is_match(opening.lead))
            } else {
                Ok((String::new(), self.blocks(a, b)?))
            }
        })?;
        if let Some(control) = opening.control {
            if !first.is_empty() || !PARAGRAPH_OPEN.is_match(&rest) {
                first = format!("{control} {first}");
            } else {
                rest = PARAGRAPH_TAG
                    .replace(&rest, |caps: &regex::Captures<'_>| {
                        format!("{}{control} ", &caps[1])
                    })
                    .into_owned();
            }
        }
        Ok(opening.close(&first, &rest))
    }

    /// Lifts the first paragraph of `b` onto the opening line, as text or (`element`) as its `<p>`.
    /// A lead with no old paragraph is marked inline; that old block stays a deleted block (carve#7965).
    fn lifted_lead(
        &self,
        a: &[Value],
        b: &[Value],
        element: bool,
    ) -> Result<(String, String), Error> {
        let steps = align(a, b, Some(compatible));
        let lead_at = b.first().and_then(|first| {
            steps
                .iter()
                .position(|step| step.next.is_some_and(|n| std::ptr::eq(n, first)))
        });
        let Some(at) = lead_at else {
            return Ok((String::new(), self.steps_html(&steps, None)?));
        };
        match self.lead_line(steps[at])? {
            Some(lead) => {
                let first = if element {
                    format!("{}{}</p>", lead.open, lead.text)
                } else {
                    lead.text
                };
                Ok((first, self.steps_html(&steps, Some((at, &lead.kept)))?))
            }
            None => Ok((String::new(), self.steps_html(&steps, None)?)),
        }
    }

    /// The lead paragraph of a step: diffed against an old paragraph, or marked new with the old block kept deleted.
    fn lead_line(&self, lead: Step<'_>) -> Result<Option<LeadLine>, Error> {
        let Some(next) = lead.next else {
            return Ok(None);
        };
        let paired = lead.old.is_some_and(|old| kind(old) == "paragraph");
        let html = if paired {
            self.block(lead)?
        } else {
            self.fragment(self.next, next, false)?
        };
        let Some(found) = LEAD_PARAGRAPH.captures(&html) else {
            return Ok(None);
        };
        let (text, kept) = match lead.old {
            _ if paired => (found[2].to_string(), String::new()),
            Some(old) => (
                marker(Kind::New, &found[2]),
                block_marker(Kind::Old, &self.fragment(self.old, old, true)?),
            ),
            None => (marker(Kind::New, &found[2]), String::new()),
        };
        Ok(Some(LeadLine {
            open: found[1].to_string(),
            text,
            kept,
        }))
    }

    /// Each step's block, one per line; `skip` writes its kept HTML in place of one step.
    fn steps_html(&self, steps: &[Step<'_>], skip: Option<(usize, &str)>) -> Result<String, Error> {
        let mut out = Vec::new();
        for (at, step) in steps.iter().enumerate() {
            let html = match skip {
                Some((index, kept)) if index == at => kept.to_string(),
                _ => self.block(*step)?,
            };
            if !html.is_empty() {
                out.push(html);
            }
        }
        Ok(out.join("\n"))
    }

    /// A whole inserted or deleted item or description, marked block by block in render's layout (carve#7966).
    fn marked_blocks(
        &self,
        side: Kind,
        blocks: &[Value],
        task: bool,
        html: &str,
    ) -> Result<String, Error> {
        let Some(opening) = Opening::read(html, task) else {
            return Ok(marked_whole(html, side));
        };
        let deleted = side == Kind::Old;
        let doc = if deleted { self.old } else { self.next };
        let checkbox = opening.control.map_or(String::new(), |c| format!("{c} "));
        self.with_inner(|| {
            let lead = if opening.lead_on_line(blocks.first()) {
                let html = self.fragment(doc, &blocks[0], deleted)?;
                LEAD_PARAGRAPH
                    .captures(&html)
                    .map(|found| (found[1].to_string(), found[2].to_string()))
            } else {
                None
            };
            let first = match &lead {
                None => marker(side, &checkbox),
                Some((open, text)) if PARAGRAPH_OPEN.is_match(opening.lead) => format!(
                    "{}{open}{}</p>",
                    marker(side, &checkbox),
                    marker(side, text)
                ),
                Some((_, text)) => marker(side, &format!("{checkbox}{text}")),
            };
            let mut rest = Vec::new();
            for block in &blocks[usize::from(lead.is_some())..] {
                let marked = block_marker(side, &self.fragment(doc, block, deleted)?);
                if !marked.is_empty() {
                    rest.push(marked);
                }
            }
            Ok(opening.close(&first, &rest.join("\n")))
        })
    }

    fn definition_element(
        &self,
        list: &Value,
        item: &Value,
        source: Source,
    ) -> Result<String, Error> {
        let one = only_child(list, item);
        let mut html = self.source_fragment(source, &one)?;
        if source == Source::Deleted {
            html = self.old_tasks.restore(item, html);
        }
        let element = match kind(item) {
            "definition_term" => TERM.find(&html).map_or("", |m| m.as_str()),
            "definition_description" => DESCRIPTION.find(&html).map_or("", |m| m.as_str()),
            _ => {
                let start = html.find('>').map_or(0, |at| at + 1);
                let end = html.rfind("</dl>").unwrap_or(html.len()).max(start);
                html[start..end].trim()
            }
        };
        Ok(indent_html(element, -1))
    }

    pub(super) fn definition_list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut parts = Vec::new();
        for step in align(children(a), children(b), Some(compatible)) {
            let step = self.settled(step, |source, element| {
                self.definition_element(if source == Source::Next { b } else { a }, element, source)
            })?;
            let written = match (step.kind, step.old, step.next) {
                (Kind::Same, _, Some(next)) => {
                    vec![self.definition_element(b, next, Source::Next)?]
                }
                (Kind::Old, Some(old), _) => {
                    let html = self.definition_element(a, old, Source::Deleted)?;
                    vec![self.whole_definition(Kind::Old, old, &html)?]
                }
                (Kind::New, _, Some(next)) => {
                    let html = self.definition_element(b, next, Source::Next)?;
                    vec![self.whole_definition(Kind::New, next, &html)?]
                }
                (Kind::Pair, Some(old), Some(next)) => self.paired_definition(a, b, old, next)?,
                _ => Vec::new(),
            };
            parts.extend(written.iter().map(|part| indent_html(part, 1)));
        }
        Ok(with_inside(&html, &format!("\n{}\n", parts.join("\n"))))
    }

    fn whole_definition(&self, side: Kind, node: &Value, html: &str) -> Result<String, Error> {
        if kind(node) == "definition_description" {
            self.marked_blocks(side, children(node), false, html)
        } else {
            Ok(marked_whole(html, side))
        }
    }

    fn paired_definition(
        &self,
        a: &Value,
        b: &Value,
        old: &Value,
        next: &Value,
    ) -> Result<Vec<String>, Error> {
        let next_html = self.definition_element(b, next, Source::Next)?;
        if let (Some(left), Some(right)) = (definition_inlines(old), definition_inlines(next))
            && !ANY_PARAGRAPH.is_match(&next_html)
        {
            return Ok(vec![with_inside(&next_html, &self.inlines(left, right)?)]);
        }
        if kind(old) == "definition_description" && kind(next) == "definition_description" {
            return Ok(vec![self.nested_blocks(
                children(old),
                children(next),
                false,
                &next_html,
            )?]);
        }
        let old_html = self.definition_element(a, old, Source::Deleted)?;
        Ok(vec![
            marked_whole(&old_html, Kind::Old),
            marked_whole(&next_html, Kind::New),
        ])
    }
}

fn set_li_value(html: &str, value: i64) -> String {
    let Some(open_end) = html.find('>') else {
        return html.to_string();
    };
    if !html.starts_with("<li") || html[..open_end].contains(" value=") {
        return html.to_string();
    }
    format!("<li value=\"{value}\"{}", &html[3..])
}
