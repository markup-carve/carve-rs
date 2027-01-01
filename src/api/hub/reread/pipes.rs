//! cmark-gfm drops one backslash before a table pipe at every run length,
//! comrak only after an odd run (carve#7101). Before comrak reads the input, a
//! pipe after an even run becomes a punctuation key, which splits no cell and
//! flanks emphasis as the pipe does; [`settle`] reads it back. In a table cell
//! a backslash and the key are the pipe, in literal and escaped content alike;
//! elsewhere the key alone is.

use super::super::enclosing::enclosing;
use comrak::nodes::{AstNode, NodeValue};

/// Punctuation that stands in for the pipe; the first one the input lacks.
const KEYS: [char; 4] = ['\u{2016}', '\u{2051}', '\u{2E17}', '\u{203B}'];
/// More of it, for an input that holds all of [`KEYS`].
const MORE_KEYS: [std::ops::RangeInclusive<char>; 3] = [
    '\u{2020}'..='\u{2027}',
    '\u{2030}'..='\u{2043}',
    '\u{2E00}'..='\u{2E2E}',
];

fn free_key(input: &str) -> Option<char> {
    KEYS.into_iter().find(|&k| !input.contains(k)).or_else(|| {
        let held: std::collections::HashSet<char> =
            input.chars().filter(|c| !c.is_ascii()).collect();
        let mut more = MORE_KEYS.into_iter().flatten();
        more.find(|key| !held.contains(key))
    })
}

/// Whether `input` holds a pipe behind at least two backslashes, so that one may stand behind an even run.
pub(in crate::api::hub) fn may_hold_even_run(input: &str) -> bool {
    input.contains("\\\\|")
}

/// The input with each such pipe swapped for the key, or `None`.
pub(in crate::api::hub) fn rewrite(input: &str) -> Option<(String, char)> {
    if !may_hold_even_run(input) {
        return None;
    }
    let key = free_key(input)?;
    let mut out = String::with_capacity(input.len() + 16);
    let mut run = 0usize;
    for ch in input.chars() {
        if ch == '|' && run >= 2 && run.is_multiple_of(2) {
            out.push(key);
        } else {
            out.push(ch);
        }
        run = if ch == '\\' { run + 1 } else { 0 };
    }
    Some((out, key))
}

pub(in crate::api::hub) fn settle<'a>(root: &'a AstNode<'a>, key: char) {
    let escaped = format!("\\{key}");
    let is_cell = |n: &'a AstNode<'a>| matches!(n.data.borrow().value, NodeValue::TableCell);
    for (node, cell) in enclosing(root, is_cell) {
        let mut back = |text: &mut String| {
            if !text.contains(key) {
                return;
            }
            let unescaped = if cell.is_some() {
                text.replace(&escaped, "|")
            } else {
                std::mem::take(text)
            };
            *text = unescaped.replace(key, "|");
        };
        restore(&mut node.data.borrow_mut().value, key, &mut back);
    }
}

/// Applies `back` to every string of `value` that can hold `key`.
pub(in crate::api::hub) fn restore(
    value: &mut NodeValue,
    key: char,
    back: &mut impl FnMut(&mut String),
) {
    match value {
        NodeValue::Text(text) if text.contains(key) => {
            let mut owned = text.to_string();
            back(&mut owned);
            *text = owned.into();
        }
        NodeValue::Code(code) => back(&mut code.literal),
        NodeValue::CodeBlock(code) => {
            back(&mut code.literal);
            back(&mut code.info);
        }
        NodeValue::HtmlBlock(html) => back(&mut html.literal),
        NodeValue::HtmlInline(html) => back(html),
        NodeValue::Math(math) => back(&mut math.literal),
        NodeValue::Link(link) | NodeValue::Image(link) => {
            back(&mut link.url);
            back(&mut link.title);
        }
        NodeValue::FootnoteReference(note) => back(&mut note.name),
        NodeValue::FootnoteDefinition(note) => back(&mut note.name),
        _ => {}
    }
}
