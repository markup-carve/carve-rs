//! The openers `^[` of the texts before a missing node (C2-I-089), each looked at once per inline list.

use super::super::node::{N, id, text};
use super::super::state::Writer;
use super::{Check, escape_at, is_escaped};
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::write::grammar;
use crate::write::node::kind;

#[cfg(test)]
thread_local! {
    /// The nodes the scans read.
    pub(super) static NODES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How far the texts of one inline list are scanned. Every `^[` in front of `end` takes a backslash, except those whose
/// backslash was taken out again since.
#[derive(Default)]
pub(in crate::write) struct NoteScan {
    /// The backing slice of the list and its first node: the slice alone can be the reused allocation of another list.
    list: (usize, usize),
    end: usize,
    /// Each scanned text that holds a `^[`, with its index.
    holders: Vec<(usize, usize)>,
    /// The entries of `holders` by text, filled up once a backslash was taken out.
    indexed: AddrMap<usize, usize>,
    /// How many entries of `Check::bared` were read.
    read: usize,
    /// The openers in front of `end` to look at again, by index and byte.
    reopened: Vec<(usize, usize)>,
}

impl NoteScan {
    /// Takes over the backslashes taken out since the last call.
    fn read_bared(&mut self, bared: &[(usize, usize)]) {
        let new = bared.get(self.read..).unwrap_or_default();
        self.read = bared.len();
        if new.is_empty() {
            return;
        }
        self.indexed.extend(self.holders.drain(..));
        for (node, at) in new {
            if let Some(&index) = self.indexed.get(node) {
                // The byte is the caret of an opener or its bracket.
                self.reopened.push((index, *at));
                self.reopened
                    .extend(at.checked_sub(1).map(|at| (index, at)));
            }
        }
    }

    /// The openers of `before` that are bare again, in written order.
    fn take_reopened<'t>(&mut self, before: &[N<'t>]) -> Vec<(N<'t>, usize)> {
        let mut again: Vec<_> = self
            .reopened
            .extract_if(.., |(index, _)| *index < before.len())
            .collect();
        again.sort_unstable();
        again.dedup();
        again
            .into_iter()
            .filter_map(|(index, at)| Some((*before.get(index)?, at)))
            .filter(|&(node, at)| opens_note(node, at))
            .collect()
    }

    /// The openers of `before` to look at, in written order.
    fn openers<'t>(&mut self, before: &[N<'t>]) -> Vec<(N<'t>, usize)> {
        let mut found = self.take_reopened(before);
        for (index, &node) in before.iter().enumerate().skip(self.end) {
            #[cfg(test)]
            NODES_READ.with(|read| read.set(read.get() + 1));
            if kind(node) != NodeKind::Text {
                continue;
            }
            let known = found.len();
            let openers = text(node).match_indices(grammar::INLINE_NOTE);
            found.extend(openers.map(|(at, _)| (node, at)));
            if found.len() > known {
                self.holders.push((id(node), index));
            }
        }
        self.end = self.end.max(before.len());
        found
    }
}

fn opens_note(node: N<'_>, at: usize) -> bool {
    text(node)
        .get(at..)
        .is_some_and(|rest| rest.starts_with(grammar::INLINE_NOTE))
}

/// C2-I-089, C2-W-125: a text `^[` before the node that reads as a note closing only through a caret
/// pair in it is text, and its caret pairs are ordinary brackets, so the node in its span does not
/// form. Its bracket takes the backslash (C2-W-090); escaping one can make the next `^[` such a note,
/// so each of them takes one.
pub(super) fn escape_text_note<'t>(w: &Writer<'t>, c: &mut Check<'t>, before: &[N<'t>]) -> bool {
    let Some(first) = before.first() else {
        return false;
    };
    let list = (before.as_ptr() as usize, id(*first));
    let same_list = c.note_scan.take().filter(|scan| scan.list == list);
    let mut scan = same_list.unwrap_or_else(|| {
        Box::new(NoteScan {
            list,
            read: c.bared.len(),
            ..NoteScan::default()
        })
    });
    scan.read_bared(&c.bared);
    let mut asked = false;
    for (node, at) in scan.openers(before) {
        if !is_escaped(w, c, node, at) && !is_escaped(w, c, node, at + 1) {
            asked |= escape_at(w, c, node, at + 1);
        }
    }
    c.note_scan = Some(scan);
    asked
}
