//! Keep generated labels in deleted fragments at their original document positions.
use super::includes::in_place;
use super::{Diff, Error, Tree};
use crate::view::JsonTree;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Document-order admonition identities before fragment rendering resets them.
pub(super) fn admonition_ranks<T: JsonTree>(root: &T) -> HashMap<usize, usize> {
    let mut ranks = HashMap::new();
    let mut rank = 0;
    let placing = placing_directive(root);
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.field("title").and_then(T::items).is_some() {
            if node.field("type").and_then(T::string) == Some("admonition") && !authored_name(node)
            {
                rank += 1;
                ranks.insert(std::ptr::from_ref(node) as usize, rank);
            } else if placing == Some(std::ptr::from_ref(node) as usize) {
                rank += 1;
            }
        }
        if let Some(children) = node.field("children").and_then(T::items) {
            pending.extend(children.iter().rev());
        }
    }
    ranks
}

fn authored_name<T: JsonTree>(node: &T) -> bool {
    node.field("attrs")
        .and_then(|attrs| attrs.field("keyValues"))
        .and_then(T::items)
        .is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry
                    .items()
                    .and_then(|pair| pair.first())
                    .and_then(T::string)
                    .is_some_and(|key| {
                        key.eq_ignore_ascii_case("aria-label")
                            || key.eq_ignore_ascii_case("aria-labelledby")
                    })
            })
        })
}

fn has_note_call<T: JsonTree>(root: &T) -> bool {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if matches!(
            node.field("type").and_then(T::string),
            Some("footnote_ref" | "inline_footnote")
        ) {
            return true;
        }
        if let Some(children) = node.field("children").and_then(T::items) {
            pending.extend(children);
        }
    }
    false
}

fn placing_directive<T: JsonTree>(root: &T) -> Option<usize> {
    if !has_note_call(root) {
        return None;
    }
    notes_directive(root.field("children").and_then(T::items)?)
        .map(|child| std::ptr::from_ref(child) as usize)
}

/// The directive of a document that places the footnote section (C2-H-158).
pub(super) fn notes_directive<T: JsonTree>(blocks: &[T]) -> Option<&T> {
    in_place(blocks).find(|block| {
        block.field("type").and_then(T::string) == Some("directive")
            && block.field("kind").and_then(T::string) == Some("footnotes")
    })
}

pub(super) fn reconcile_if_needed(
    diff: &Diff<'_>,
    before: &Tree,
    html: String,
) -> Result<String, Error> {
    if !html.contains("<del class=\"carve-diff\">") || !html.contains("aria-labelledby=") {
        return Ok(html);
    }
    let old_html = diff.old_host().render_tree(before, &diff.old_options())?;
    Ok(reconcile(&html, &old_html))
}

static LABEL: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r#"\saria-labelledby=(?:"([^"]*)"|'([^']*)')"#).ok());
static TAG: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"</?[A-Za-z]").ok());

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
    let Some(tag_pattern) = TAG.as_ref() else {
        return html.to_string();
    };
    let mut out = String::new();
    let mut last = 0;
    let mut inserted = Vec::new();
    for found in tag_pattern.find_iter(html) {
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
    let Some(label_pattern) = LABEL.as_ref() else {
        return html.to_string();
    };
    let expected: Vec<String> = label_pattern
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
        actual += label_pattern.captures_iter(tag).count();
        tag.to_string()
    });
    if actual != expected.len() {
        return html.to_string();
    }
    let mut at = 0;
    map_old_tags(html, |tag| {
        label_pattern
            .replace_all(tag, |caps: &regex::Captures<'_>| {
                let quote = if caps.get(1).is_some() { '"' } else { '\'' };
                let value = &expected[at];
                at += 1;
                format!(" aria-labelledby={quote}{value}{quote}")
            })
            .into_owned()
    })
}
