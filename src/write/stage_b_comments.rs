//! C2-B-133: `%%` behind whitespace opens a line comment, which can take the closer of the node that holds it.

use super::super::check::{Check, escape_at};
use super::super::inline::{is_line_comment, unmarked_content, written_slots};
use super::super::node::{N, for_each_slot, id, kind, list, text};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::LINE_COMMENT;
use std::collections::HashSet;

/// Escapes the percent signs of text that open a line comment, which hides what the comparison would ask for.
pub(super) fn escape_comment_text<'t>(w: &mut Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    let texts = texts_with_percent_signs(group);
    let behind_blanks = if texts
        .iter()
        .any(|node| text(*node).starts_with(LINE_COMMENT))
    {
        texts_behind_blanks(w, group)
    } else {
        HashSet::new()
    };
    for node in texts {
        let value = text(node);
        for (at, pair) in value.as_bytes().windows(LINE_COMMENT.len()).enumerate() {
            let is_open = match at.checked_sub(1) {
                None => behind_blanks.contains(&id(node)),
                Some(before) => value.get(..=before).is_some_and(ends_blank),
            };
            if is_open && pair == LINE_COMMENT.as_bytes() {
                escape_at(w, check, node, at);
                // The fallback keeps the escape also where a trial of the comparison placed it first.
                check.rowless_trials.remove(&(id(node), at));
            }
        }
    }
}

fn ends_blank(value: &str) -> bool {
    value.ends_with([' ', '\t'])
}

fn texts_with_percent_signs(group: Arr<'_>) -> Vec<N<'_>> {
    let mut texts = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) != NodeKind::Text {
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        } else if text(node).contains(LINE_COMMENT) {
            texts.push(node);
        }
    }
    texts
}

/// What stands in front of a node in its list. In a comment, everything up to the next hard break is no text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    Blank,
    Comment,
    Other,
}

impl Before {
    fn behind(self, w: &Writer<'_>, node: N<'_>) -> Self {
        match kind(node) {
            NodeKind::Comment if is_line_comment(node) => Self::Comment,
            NodeKind::HardBreak if !w.sp.lost.contains_place(id(node), None) => Self::Other,
            _ if self == Self::Comment => self,
            NodeKind::SoftBreak if !w.sp.lost.contains_place(id(node), None) => Self::Other,
            NodeKind::HardBreak | NodeKind::SoftBreak | NodeKind::NonBreakingSpace => Self::Blank,
            NodeKind::Text if text(node).is_empty() => self,
            NodeKind::Text if ends_blank(text(node)) => Self::Blank,
            _ => Self::Other,
        }
    }
}

/// A step of the walk over one list.
enum Step<'t> {
    Node(N<'t>),
    /// The parenthesis behind the base of a ruby.
    Mark,
}

/// The texts below `group` that start behind a blank of another node, such as the space of a lost break (C2-W-067).
fn texts_behind_blanks<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut lists = vec![group];
    while let Some(nodes) = lists.pop() {
        let mut before = Before::Other;
        let mut pending: Vec<_> = nodes.iter().rev().map(Step::Node).collect();
        while let Some(step) = pending.pop() {
            let Step::Node(node) = step else {
                if before == Before::Blank {
                    before = Before::Other;
                }
                continue;
            };
            if kind(node) == NodeKind::Ruby {
                push_ruby(node, &mut pending, &mut lists);
            } else if let Some(content) = unmarked_content(w, node) {
                pending.extend(content.iter().rev().map(Step::Node));
            } else {
                if before == Before::Blank && kind(node) == NodeKind::Text {
                    found.insert(id(node));
                }
                before = before.behind(w, node);
                lists.extend(written_slots(w, node));
            }
        }
    }
    found
}

/// The first base of a ruby has no mark in front of it (C2-A-175).
fn push_ruby<'t>(ruby: N<'t>, pending: &mut Vec<Step<'t>>, lists: &mut Vec<Arr<'t>>) {
    pending.push(Step::Mark);
    let pairs = list(ruby, "pairs").unwrap_or_else(Arr::empty);
    for (at, pair) in pairs.iter().enumerate() {
        lists.extend(list(pair, "annotation"));
        let base = list(pair, "base").unwrap_or_else(Arr::empty);
        if at == 0 {
            pending.extend(base.iter().rev().map(Step::Node));
        } else {
            lists.push(base);
        }
    }
}
