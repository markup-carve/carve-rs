//! Keep generated labels in deleted fragments at their original document positions.
use super::{Diff, Error, Tree, Value};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Document-order admonition identities before fragment rendering resets them.
pub(super) fn admonition_ranks(root: &Value) -> HashMap<usize, usize> {
    let mut ranks = HashMap::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node["type"] == "admonition" {
            let rank = ranks.len() + 1;
            ranks.insert(std::ptr::from_ref(node) as usize, rank);
        }
        if let Some(children) = node["children"].as_array() {
            pending.extend(children.iter().rev());
        }
    }
    ranks
}

pub(super) fn reconcile_if_needed(
    diff: &Diff<'_>,
    before: &Tree,
    html: String,
) -> Result<String, Error> {
    if !html.contains("<del class=\"carve-diff\">") || !html.contains("aria-labelledby=\"adm-") {
        return Ok(html);
    }
    let old_html = diff.old_host().render_tree(before, &diff.old_options())?;
    Ok(reconcile(&html, &old_html))
}

static LABEL: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"\saria-labelledby=(?:"([^"]*)"|'([^']*)')"#).expect("fixed label regex")
});
static TAG: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"</?[A-Za-z]").expect("fixed HTML tag regex"));

fn tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, ch) in html[start..].char_indices() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '>') => return Some(start + offset + 1),
            _ => {}
        }
    }
    None
}

pub(super) fn map_live_tags(html: &str, mut visit: impl FnMut(&str) -> String) -> String {
    let re = regex::Regex::new(r"</?[A-Za-z]").expect("fixed tag regex");
    let mut out = String::new();
    let mut last = 0;
    let mut hidden: Vec<bool> = Vec::new();
    for found in re.find_iter(html) {
        if found.start() < last {
            continue;
        }
        let Some(end) = tag_end(html, found.start()) else {
            break;
        };
        out.push_str(&html[last..found.start()]);
        let tag = &html[found.start()..end];
        if tag.starts_with("</del") {
            hidden.pop();
            out.push_str(tag);
        } else if tag.starts_with("<del") {
            let behind = hidden.last().copied().unwrap_or(false);
            hidden.push(behind || tag.contains("class=\"carve-diff\""));
            out.push_str(tag);
        } else if hidden.last() == Some(&true) {
            out.push_str(tag);
        } else {
            out.push_str(&visit(tag));
        }
        last = end;
    }
    out.push_str(&html[last..]);
    out
}

fn map_old_tags(html: &str, mut visit: impl FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut inserted = Vec::new();
    for found in TAG.find_iter(html) {
        if found.start() < last {
            continue;
        }
        let Some(end) = tag_end(html, found.start()) else {
            break;
        };
        out.push_str(&html[last..found.start()]);
        let tag = &html[found.start()..end];
        if tag.starts_with("</ins") {
            inserted.pop();
            out.push_str(tag);
        } else if tag.starts_with("<ins") {
            let hidden = inserted.last() == Some(&true) || tag.contains("class=\"carve-diff\"");
            inserted.push(hidden);
            out.push_str(tag);
        } else if inserted.last() == Some(&true) {
            out.push_str(tag);
        } else {
            out.push_str(&visit(tag));
        }
        last = end;
    }
    out.push_str(&html[last..]);
    out
}

/// The old-side labels are in the same order as the before render. A profile
/// that removes a label changes the count, in which case the fragment is kept.
pub(super) fn reconcile(html: &str, canonical: &str) -> String {
    let expected: Vec<String> = LABEL
        .captures_iter(canonical)
        .map(|caps| {
            caps.get(1)
                .or_else(|| caps.get(2))
                .map_or("", |m| m.as_str())
                .to_string()
        })
        .collect();
    let mut actual = 0;
    map_old_tags(html, |tag| {
        actual += LABEL.captures_iter(tag).count();
        tag.to_string()
    });
    if actual != expected.len() {
        return html.to_string();
    }
    let mut at = 0;
    map_old_tags(html, |tag| {
        LABEL
            .replace_all(tag, |caps: &regex::Captures<'_>| {
                let quote = if caps.get(1).is_some() { '"' } else { '\'' };
                let value = &expected[at];
                at += 1;
                format!(" aria-labelledby={quote}{value}{quote}")
            })
            .into_owned()
    })
}
