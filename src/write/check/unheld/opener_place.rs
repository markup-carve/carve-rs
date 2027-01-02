//! Where the opener of a parse node stands in the texts of the tree.

use super::super::super::node::{id, kind, span, text};
use super::super::{Check, opener_shift};
use super::lines::to_content;
use super::{WrittenMap, WrittenText};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::{self, byte};

/// The byte of the value of text `k` of `map` that its spelling holds at content offset `at`, where it is one; a
/// backslash the writer added is none.
fn value_offset(map: &WrittenMap<'_>, content: &str, k: usize, at: usize) -> Option<usize> {
    let t = map.texts.get(k)?;
    let value = text(t.node).as_bytes();
    let spelled = content.as_bytes().get(t.start..t.end)?;
    let (mut si, mut vi) = match map.walked.get() {
        Some((walked, si, vi)) if walked == k && t.start + si <= at => (si, vi),
        _ => (0, 0),
    };
    while si < spelled.len() && vi < value.len() {
        if spelled.get(si) == value.get(vi) {
            if t.start + si == at {
                map.walked.set(Some((k, si, vi)));
                return Some(vi);
            }
            vi += 1;
        }
        si += 1;
    }
    None
}

/// C2-W-088: whether the parse opened a link on a bracket in the label of a tree link, whose own bracket then reads as
/// text. The case-five backslash on the inner bracket does not cancel the kind of that link.
pub(super) fn takes_late_label(c: &Check<'_>, x: &WrittenText<'_>, offset: usize) -> bool {
    x.in_late_label
        && text(x.node).as_bytes().get(offset) == Some(&byte::LBRACKET)
        && c.closers.contains(&(id(x.node), offset))
}

/// The tree text and value offset of the opener of the parse node `node`, where it opens at or behind `behind` on a
/// text the round wrote and the tree holds no node of its type there.
pub(in crate::write::check) fn unheld_opener<'m, 't>(
    map: &'m WrittenMap<'t>,
    lines: &[(usize, usize)],
    content: &str,
    node: V<'_>,
    behind: usize,
) -> Option<(&'m WrittenText<'t>, usize)> {
    let t = kind(node);
    if matches!(t, NodeKind::Text | NodeKind::SoftBreak) {
        return None;
    }
    let at = span(node)
        .and_then(|(s, _)| to_content(lines, content, s))
        .filter(|&at| at >= behind && !map.held.contains(&(t, at)))?;
    let owner_of = |at: usize| {
        let k = map
            .texts
            .partition_point(|x| x.start <= at)
            .checked_sub(1)?;
        let x = map.texts.get(k).filter(|x| at < x.end)?;
        Some((x, value_offset(map, content, k, at)?))
    };
    let shift = opener_shift(node);
    owner_of(at + shift).or_else(|| {
        // C2-W-090: the shifted target may belong to a tree dash.
        if shift == 0 {
            return None;
        }
        owner_of(at + grammar::prefix_offset(node))
    })
}
