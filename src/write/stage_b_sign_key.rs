//! C2-W-117: which sign of a tree and of its parse is the same one. A text such as `<===>` can read back as a sign too, and
//! that one stands beside the rest of its text, so it does not make up for a sign of the tree that is lost.

use super::super::node::{N, kind, s, text};
use super::super::smart::source;
use crate::ast::NodeKind;
use crate::view::Arr;

/// The longest arrow has no more characters than this, so those farther away tell nothing.
const NEAR: usize = 4;

/// A sign by its kind and the characters of signs right beside it. Those can stand in a text or in another sign: a sign
/// that is kept has the same ones where the text in front of it reads as a sign.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(in crate::write) struct SignKey<'t> {
    kind: &'t str,
    before: String,
    behind: String,
}

impl<'t> SignKey<'t> {
    /// The key of the node at `at` in `nodes`, or `None` where that is no sign.
    pub(in crate::write) fn of(nodes: Arr<'t>, at: usize) -> Option<Self> {
        let sign = nodes
            .get(at)
            .filter(|node| kind(*node) == NodeKind::SmartPunctuation)?;
        let first = at.saturating_sub(NEAR);
        let before = (first..at)
            .rev()
            .map_while(|at| nodes.get(at).and_then(spelled));
        let behind = (at + 1..=at + NEAR).map_while(|at| nodes.get(at).and_then(spelled));
        // A brace in front of a mark or behind it is what a lost wrapper left, as in `{-` and `-}`.
        let before = near(before.flat_map(|text| text.bytes().rev()), b'{');
        Some(Self {
            kind: s(sign, "kind").unwrap_or_default(),
            before: before.chars().rev().collect(),
            behind: near(behind.flat_map(str::bytes), b'}'),
        })
    }
}

/// What the source holds for a text or a sign.
fn spelled(node: N<'_>) -> Option<&str> {
    match kind(node) {
        NodeKind::Text => Some(text(node)),
        NodeKind::SmartPunctuation => Some(source(node)),
        _ => None,
    }
}

/// The first bytes that can join a sign, without the last one where `brace` follows it.
fn near(mut bytes: impl Iterator<Item = u8>, brace: u8) -> String {
    let mut found = String::new();
    while found.len() < NEAR
        && let Some(byte) = bytes.next()
    {
        if byte == brace {
            found.pop();
        }
        if !matches!(byte, b'!' | b'<' | b'=' | b'>' | b'-' | b'.' | b'+') {
            break;
        }
        found.push(char::from(byte));
    }
    found
}
