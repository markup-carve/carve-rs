//! C2-W-117: which sign of a tree and of its parse is the same one. A text such as `<===>` can read back as a sign too, and
//! that one stands beside the rest of its text, so it does not make up for a sign of the tree that is lost.

use super::super::node::{kind, s, text};
use crate::ast::NodeKind;
use crate::view::Arr;

/// The longest arrow has no more characters than this, so those farther away tell nothing.
const NEAR: usize = 4;

/// A sign by its kind and the characters of signs that the texts right beside it hold.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(in crate::write) struct SignKey<'t> {
    kind: &'t str,
    before: &'t str,
    behind: &'t str,
}

impl<'t> SignKey<'t> {
    /// The key of the node at `at` in `nodes`, or `None` where that is no sign.
    pub(in crate::write) fn of(nodes: Arr<'t>, at: usize) -> Option<Self> {
        let sign = nodes
            .get(at)
            .filter(|node| kind(*node) == NodeKind::SmartPunctuation)?;
        let text_at = |at: usize| {
            let beside = nodes.get(at).filter(|node| kind(*node) == NodeKind::Text);
            beside.map(text).unwrap_or_default()
        };
        Some(Self {
            kind: s(sign, "kind").unwrap_or_default(),
            before: at.checked_sub(1).map_or("", |at| tail(text_at(at))),
            behind: head(text_at(at + 1)),
        })
    }
}

const fn is_part(byte: u8) -> bool {
    matches!(byte, b'!' | b'<' | b'=' | b'>' | b'-' | b'.' | b'+')
}

/// The end of `text` that can join a sign. The mark behind a brace is what a lost wrapper left, as in `{-`.
fn tail(text: &str) -> &str {
    let bytes = text.bytes().rev();
    let mut count = bytes.take(NEAR).take_while(|byte| is_part(*byte)).count();
    let start = text.len() - count;
    if count > 0 && text.get(..start).is_some_and(|text| text.ends_with('{')) {
        count -= 1;
    }
    text.get(text.len() - count..).unwrap_or_default()
}

/// The start of `text` that can join a sign, without the mark in front of a brace.
fn head(text: &str) -> &str {
    let bytes = text.bytes();
    let mut end = bytes.take(NEAR).take_while(|byte| is_part(*byte)).count();
    if end > 0 && text.get(end..).is_some_and(|text| text.starts_with('}')) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}
