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
        let Some(close) = closing_bracket(form, name) else {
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
fn closing_bracket(form: &str, name: &str) -> Option<usize> {
    let open = name.len() + 2;
    if !form.starts_with(&format!(":{name}[")) {
        return None;
    }
    let mut depth = 1usize;
    let mut escaped = false;
    for (offset, byte) in form.bytes().enumerate().skip(open) {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}
