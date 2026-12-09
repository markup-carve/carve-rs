//! List items and descriptions in a diff, laid out as render writes them (C2-H-219).

use super::layout::indent_html;
use super::{
    Diff, Error, Kind, Step, Value, align, children, compatible, inside, kind, marker,
    replace_text_element, with_inside,
};
use serde_json::json;
use std::sync::LazyLock;

#[allow(clippy::expect_used)]
static CONTROL: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"<input\b[^>]*>").expect("fixed control regex"));
#[allow(clippy::expect_used)]
static HOLDER: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^<(li|dd)\b[^>]*>").expect("fixed holder regex"));
#[allow(clippy::expect_used)]
static PARAGRAPH_OPEN: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^<p\b[^>]*>").expect("fixed paragraph regex"));
#[allow(clippy::expect_used)]
static LEAD_PARAGRAPH: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^(?s)<p\b[^>]*>(.*?)</p>(?:\n|$)").expect("fixed paragraph regex")
});
#[allow(clippy::expect_used)]
static ANY_PARAGRAPH: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"<p[\s>]").expect("fixed paragraph regex"));

impl Diff<'_> {
    /// One item of `list` as its own `<li>`, relative to its own column.
    fn list_item(&self, list: &Value, item: &Value, deleted: bool) -> Result<String, Error> {
        let mut one = list.clone();
        one["children"] = json!([item]);
        let mut html = self.fragment(if deleted { self.old } else { self.next }, &one, deleted)?;
        if deleted {
            html = self.old_tasks.restore(item, html);
        }
        let Some(start) = html.find("<li") else {
            return Ok(String::new());
        };
        let Some(end) = html.rfind("</li>") else {
            return Ok(String::new());
        };
        Ok(indent_html(&html[start..end + 5], -1))
    }

    pub(super) fn list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut items = Vec::new();
        let mut live_index = 0i64;
        let mut removed = false;
        let ordered = b.pointer("/marker/kind").and_then(Value::as_str) == Some("ordered");
        let start = b
            .pointer("/marker/start")
            .and_then(Value::as_i64)
            .unwrap_or(1);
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
        let Some(first) = html.find("<li") else {
            return Ok(html);
        };
        let Some(last) = html.rfind("</li>") else {
            return Ok(html);
        };
        let line = html[..first].rfind('\n').map_or(first, |n| n + 1);
        Ok(format!(
            "{}{}{}",
            &html[..line],
            items.join("\n"),
            &html[last + 5..]
        ))
    }

    fn list_item_step(&self, a: &Value, b: &Value, step: Step<'_>) -> Result<String, Error> {
        match (step.kind, step.old, step.next) {
            (Kind::Old, Some(old), _) => {
                let old = self.list_item(a, old, true)?;
                Ok(with_inside(&old, &marker(Kind::Old, inside(&old))))
            }
            (Kind::New, _, Some(next)) => {
                let next = self.list_item(b, next, false)?;
                Ok(with_inside(&next, &marker(Kind::New, inside(&next))))
            }
            (Kind::Same, _, Some(next)) => self.list_item(b, next, false),
            (Kind::Pair, Some(old), Some(next)) => self.paired_list_item(a, b, old, next),
            _ => Ok(String::new()),
        }
    }

    fn paired_list_item(
        &self,
        a: &Value,
        b: &Value,
        old: &Value,
        next: &Value,
    ) -> Result<String, Error> {
        let next_html = self.list_item(b, next, false)?;
        if children(old).len() > 1 || children(next).len() > 1 {
            return self.nested_blocks(children(old), children(next), &next_html);
        }
        if let (Some(left), Some(right)) = (item_lead(old), item_lead(next)) {
            return Ok(replace_item_text(&next_html, &self.inlines(left, right)?));
        }
        let old_html = self.list_item(a, old, true)?;
        Ok(with_inside(
            &next_html,
            &format!(
                "{}{}",
                marker(Kind::Old, inside(&old_html)),
                marker(Kind::New, inside(&next_html))
            ),
        ))
    }

    /// The blocks of an item or description as render lays them out: tight
    /// first text on the opening line, the other blocks one step in, the
    /// closing tag on its own line.
    fn nested_blocks(&self, a: &[Value], b: &[Value], next_html: &str) -> Result<String, Error> {
        let Some(open) = HOLDER.captures(next_html) else {
            return Ok(next_html.to_string());
        };
        let open_tag = open.get(0).map_or("", |m| m.as_str());
        let tag = open.get(1).map_or("li", |m| m.as_str());
        let after_open = &next_html[open_tag.len()..];
        let control = CONTROL
            .find(after_open)
            .filter(|m| m.start() == 0)
            .map(|m| m.as_str());
        let lead = &after_open[control.map_or(0, str::len)..];
        let lead = lead.strip_prefix(' ').unwrap_or(lead);
        let tight = b.first().is_some_and(|x| kind(x) == "paragraph")
            && !lead.starts_with('\n')
            && !opens_paragraph(lead);
        let mut rest = self.nested_blocks_html(a, b)?;
        let mut first = String::new();
        if tight && let Some(paragraph) = LEAD_PARAGRAPH.captures(&rest) {
            first = paragraph.get(1).map_or("", |m| m.as_str()).to_string();
            let end = paragraph.get(0).map_or(0, |m| m.end());
            rest = rest[end..].to_string();
        }
        if let Some(control) = control {
            if !first.is_empty() || !rest.starts_with("<p") {
                first = format!("{control} {first}");
            } else {
                rest = PARAGRAPH_OPEN
                    .replace(&rest, |caps: &regex::Captures<'_>| {
                        format!("{}{control} ", &caps[0])
                    })
                    .into_owned();
            }
        }
        let body = if rest.is_empty() {
            String::new()
        } else {
            format!("\n{}\n", indent_html(&rest, 1))
        };
        Ok(format!("{open_tag}{first}{body}</{tag}>"))
    }

    /// One term or description of `list`, relative to its own column.
    fn definition_element(
        &self,
        list: &Value,
        item: &Value,
        deleted: bool,
    ) -> Result<String, Error> {
        let mut one = list.clone();
        one["children"] = json!([item]);
        let mut html = self.fragment(if deleted { self.old } else { self.next }, &one, deleted)?;
        if deleted {
            html = self.old_tasks.restore(item, html);
        }
        let tag = if kind(item) == "definition_term" {
            "dt"
        } else {
            "dd"
        };
        let Some(start) = html.find(&format!("<{tag}")) else {
            return Ok(String::new());
        };
        let close = format!("</{tag}>");
        let Some(end) = html[start..]
            .find(&close)
            .map(|at| start + at + close.len())
        else {
            return Ok(String::new());
        };
        Ok(indent_html(&html[start..end], -1))
    }

    pub(super) fn definition_list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut parts = Vec::new();
        for step in align(children(a), children(b), Some(compatible)) {
            let part = match (step.kind, step.old, step.next) {
                (Kind::Old, Some(old), _) => {
                    let old = self.definition_element(a, old, true)?;
                    with_inside(&old, &marker(Kind::Old, inside(&old)))
                }
                (Kind::New, _, Some(next)) => {
                    let next = self.definition_element(b, next, false)?;
                    with_inside(&next, &marker(Kind::New, inside(&next)))
                }
                (Kind::Same, _, Some(next)) => self.definition_element(b, next, false)?,
                (Kind::Pair, Some(old), Some(next)) => self.paired_definition(a, b, old, next)?,
                _ => continue,
            };
            parts.push(indent_html(&part, 1));
        }
        Ok(with_inside(&html, &format!("\n{}\n", parts.join("\n"))))
    }

    fn paired_definition(
        &self,
        a: &Value,
        b: &Value,
        old: &Value,
        next: &Value,
    ) -> Result<String, Error> {
        let after = self.definition_element(b, next, false)?;
        if let (Some(left), Some(right)) = (definition_inlines(old), definition_inlines(next))
            && !ANY_PARAGRAPH.is_match(&after)
        {
            return Ok(with_inside(&after, &self.inlines(left, right)?));
        }
        if kind(old) == "definition_description" && kind(next) == "definition_description" {
            return self.nested_blocks(children(old), children(next), &after);
        }
        let before = self.definition_element(a, old, true)?;
        Ok(format!(
            "{}{}",
            with_inside(&before, &marker(Kind::Old, inside(&before))),
            with_inside(&after, &marker(Kind::New, inside(&after)))
        ))
    }
}

/// Whether `html` starts with a `<p>` element (not `<pre>`).
fn opens_paragraph(html: &str) -> bool {
    html.strip_prefix("<p")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|ch| ch == '>' || ch.is_whitespace())
}

/// The inline text of an item's first block when it is a paragraph.
fn item_lead(item: &Value) -> Option<&[Value]> {
    children(item)
        .first()
        .filter(|x| kind(x) == "paragraph")
        .map(children)
}

/// The inline text of a term, or of a description that holds one paragraph.
fn definition_inlines(node: &Value) -> Option<&[Value]> {
    if kind(node) == "definition_term" {
        return Some(children(node));
    }
    match children(node) {
        [only] if kind(only) == "paragraph" => Some(children(only)),
        _ => None,
    }
}

fn replace_item_text(html: &str, body: &str) -> String {
    if let Some(control) = CONTROL.find(html) {
        replace_text_element(html, &format!("{} {body}", control.as_str()))
    } else {
        replace_text_element(html, body)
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
