//! Keep escaped closing brackets inside GFM note labels through Comrak's read.

use super::numeric_refs::unheld;
use super::reread::{line_starts, span};
use comrak::nodes::{AstNode, NodeValue};

/// Each as long as the escaped bracket, so no source position moves.
const KEYS: [char; 4] = ['§', '¶', '¤', '¿'];
/// More of them, for an input that holds all of [`KEYS`].
const MORE_KEYS: [std::ops::RangeInclusive<char>; 2] =
    ['\u{2C2}'..='\u{2C5}', '\u{2D2}'..='\u{2DF}'];

pub(super) fn rewrite(input: &str) -> Option<(String, char)> {
    if !input.contains("[^") || !input.contains("\\]") {
        return None;
    }
    let key = unheld(
        input,
        KEYS.into_iter().chain(MORE_KEYS.into_iter().flatten()),
    )?;
    let ranges = escaped_closing_ranges(input);
    if ranges.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    for (start, end) in ranges {
        out.push_str(input.get(from..start)?);
        out.push(key);
        from = end;
    }
    out.push_str(input.get(from..)?);
    Some((out, key))
}

fn escaped_closing_ranges(input: &str) -> Vec<(usize, usize)> {
    let bytes = input.as_bytes();
    let mut ranges = Vec::new();
    let mut at = 0;
    while at + 2 < bytes.len() {
        if bytes.get(at..at + 2) != Some(b"[^".as_slice()) {
            at += 1;
            continue;
        }
        let mut label = at + 2;
        let mut escaped = false;
        while let Some(&byte) = bytes.get(label) {
            if byte == b'\n' {
                break;
            }
            if escaped {
                if byte == b']' {
                    ranges.push((label - 1, label + 1));
                }
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b']' {
                break;
            }
            label += 1;
        }
        at = label.saturating_add(1);
    }
    ranges
}

/// Reads the key back in the tree of `read`. An autolink, which starts with no bracket, holds its backslashes as text.
pub(super) fn settle<'a>(root: &'a AstNode<'a>, read: &str, key: char) {
    let starts = line_starts(read);
    let mut back = |text: &mut String| {
        if text.contains(key) {
            *text = text.replace(key, "\\]");
        }
    };
    for node in root.descendants() {
        let data = &mut *node.data.borrow_mut();
        match &mut data.value {
            NodeValue::Text(text) if text.contains(key) => {
                *text = text.replace(key, "]").into();
            }
            NodeValue::Link(link) | NodeValue::Image(link) => {
                let autolink = link.url.contains(key)
                    && span(&starts, data.sourcepos, read.len()).is_some_and(|(at, _)| {
                        !matches!(read.as_bytes().get(at), Some(b'[' | b'!'))
                    });
                let bracket = if autolink { "\\]" } else { "]" };
                link.url = link.url.replace(key, bracket);
                link.title = link.title.replace(key, "]");
                for child in node.children().filter(|_| autolink) {
                    if let NodeValue::Text(text) = &mut child.data.borrow_mut().value {
                        *text = text.replace(key, bracket).into();
                    }
                }
            }
            value => super::reread::pipes::restore(value, key, &mut back),
        }
    }
}
