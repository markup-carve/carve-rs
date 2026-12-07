//! Migration notices for former semantic inline-extension spellings.

use super::LintOptions;
use crate::{diagnostic::Diagnostic, source::Source, view::V};

const NAMES: &[&str] = &["abbr", "time", "kbd", "samp", "var", "dfn"];

pub(super) fn scan(
    source: &str,
    parsed: &Source<'_>,
    opts: &LintOptions,
    values: &[V<'_>],
    out: &mut Vec<Diagnostic>,
) {
    if !super::active("deprecated-semantic-name-form", opts) {
        return;
    }
    for &node in values {
        if node.ty().as_str() != Some("inline_extension") {
            continue;
        }
        let Some(name) = node.at("name").as_str().filter(|name| NAMES.contains(name)) else {
            continue;
        };
        let Some((start, end)) = node.offsets() else {
            continue;
        };
        let Some(form) = source.get(start..end) else {
            continue;
        };
        let body_end = node
            .at("children")
            .as_array()
            .and_then(crate::view::Arr::last)
            .and_then(V::offsets)
            .map_or(name.len() + 2, |(_, end)| end.saturating_sub(start));
        let Some(close) = closing_bracket(form, name, body_end) else {
            continue;
        };
        out.push(Diagnostic::new(
            "deprecated-semantic-name-form",
            &[("name", name)],
            None,
            Some(parsed.pos(start, start + close)),
        ));
    }
}

/// Byte offset immediately after the matching bracket, before any attributes.
fn closing_bracket(form: &str, name: &str, body_end: usize) -> Option<usize> {
    let open = name.len() + 2;
    if form
        .strip_prefix(':')
        .and_then(|rest| rest.strip_prefix(name))
        .and_then(|rest| rest.strip_prefix('['))
        .is_none()
    {
        return None;
    }
    let begin = body_end.max(open);
    form.get(begin..)?.find(']').map(|at| begin + at + 1)
}
