//! comrak ends a GFM autolink before U+2069 POP DIRECTIONAL ISOLATE, while
//! cmark-gfm, GitHub and micromark keep it in the link. Before comrak reads the
//! input, each U+2069 becomes an unused format character of the same UTF-8
//! length, so no source position moves; [`settle`] reads it back.

use super::super::numeric_refs::unheld;
use comrak::nodes::AstNode;

const ISOLATE: char = '\u{2069}';

/// Format characters comrak treats like U+2069 outside autolinks.
const KEYS: [char; 13] = [
    '\u{206A}', '\u{206B}', '\u{206C}', '\u{206D}', '\u{206E}', '\u{206F}', '\u{2061}', '\u{2062}',
    '\u{2063}', '\u{2064}', '\u{FFF9}', '\u{FFFA}', '\u{FFFB}',
];

/// The input with each U+2069 swapped for the key, or `None`.
pub(in crate::api::hub) fn rewrite(input: &str) -> Option<(String, char)> {
    if !input.contains(ISOLATE) {
        return None;
    }
    let key = unheld(input, KEYS)?;
    Some((input.replace(ISOLATE, key.encode_utf8(&mut [0; 3])), key))
}

pub(in crate::api::hub) fn settle<'a>(root: &'a AstNode<'a>, key: char) {
    let mut back = |text: &mut String| {
        if text.contains(key) {
            *text = restored(text, key);
        }
    };
    for node in root.descendants() {
        super::pipes::restore(&mut node.data.borrow_mut().value, key, &mut back);
    }
}

/// `text` with the key turned back into U+2069.
pub(in crate::api::hub) fn restored(text: &str, key: char) -> String {
    text.replace(key, ISOLATE.encode_utf8(&mut [0; 3]))
}
