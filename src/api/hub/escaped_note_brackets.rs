//! Keep escaped closing brackets inside GFM note labels through Comrak's read.

use super::numeric_refs::unheld;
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

/// The length of a URI autolink at `at`, whose backslashes are literal.
fn autolink_len(input: &str, at: usize) -> Option<usize> {
    let rest = input.get(at..)?.strip_prefix('<')?;
    if super::reread::backslashes_before(input.as_bytes(), at) % 2 == 1 {
        return None;
    }
    let end = rest.find(|c: char| matches!(c, '<' | '>') || c.is_ascii_whitespace())?;
    let (scheme, _) = rest.get(..end)?.split_once(':')?;
    let named = (2..=32).contains(&scheme.len())
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b));
    (named && rest.get(end..)?.starts_with('>')).then_some(end + 2)
}

fn escaped_closing_ranges(input: &str) -> Vec<(usize, usize)> {
    let bytes = input.as_bytes();
    let mut ranges = Vec::new();
    let mut at = 0;
    while at + 2 < bytes.len() {
        if bytes.get(at..at + 2) != Some(b"[^".as_slice()) {
            at += autolink_len(input, at).unwrap_or(1);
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

pub(super) fn settle<'a>(root: &'a AstNode<'a>, key: char) {
    let mut back = |text: &mut String| {
        if text.contains(key) {
            *text = text.replace(key, "\\]");
        }
    };
    for node in root.descendants() {
        let value = &mut node.data.borrow_mut().value;
        match value {
            NodeValue::Text(text) if text.contains(key) => {
                *text = text.replace(key, "]").into();
            }
            NodeValue::Link(link) | NodeValue::Image(link) => {
                link.url = link.url.replace(key, "]");
                link.title = link.title.replace(key, "]");
            }
            _ => super::reread::pipes::restore(value, key, &mut back),
        }
    }
}
