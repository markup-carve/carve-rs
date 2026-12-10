//! C2-W-088: the chain of later braced closers that one repeated round of the kind rescue escapes (carve#8014,
//! carve#8023).

use super::super::inline::escape_offsets;
use super::super::node::{N, for_each_slot, id, span, text};
use super::super::state::Writer;
use super::{Check, closing_mark, is_escaped};
use crate::view::V;
use std::collections::{HashMap, HashSet};

/// Behind an escaped braced closer `m}`, each later `m}` of its text node ends the same node early once the one
/// before it is escaped, so the round escapes them all, up to the first `{m` of that text that opens a node in the
/// failed parse `parsed`.
pub(in crate::write) fn later_closers<'t>(
    w: &Writer<'t>,
    failed: &Check<'t>,
    parsed: Option<V<'_>>,
) -> Vec<(N<'t>, usize)> {
    let mut chains: Vec<Chain<'_, 't>> = Vec::new();
    let mut by_text: HashMap<(usize, u8), usize> = HashMap::new();
    for &(node, at) in &failed.escapes {
        if !failed.closers.contains(&(id(node), at)) {
            continue;
        }
        let b = text(node).as_bytes();
        let Some(&mark) = b.get(at).filter(|m| is_braced_mark(**m)) else {
            continue;
        };
        if b.get(at + 1) != Some(&b'}') {
            continue;
        }
        let slot = *by_text.entry((id(node), mark)).or_insert_with(|| {
            chains.push(Chain::new(w, failed, node, mark));
            chains.len() - 1
        });
        if let Some(chain) = chains.get_mut(slot) {
            chain.starts.push(at);
        }
    }
    let mut openers = ParsedOpeners::new(parsed);
    let mut later = Vec::new();
    for chain in &mut chains {
        chain.walk(&mut openers, &mut later);
    }
    later
}

/// The marks of the braced inline nodes, whose closer is `m}`.
fn is_braced_mark(mark: u8) -> bool {
    b"/*_~=^,+-".contains(&mark)
}

/// The chains of one mark in one text node: each from an escaped closer up to the first `{m` that opens a node.
struct Chain<'c, 't> {
    w: &'c Writer<'t>,
    failed: &'c Check<'t>,
    node: N<'t>,
    mark: u8,
    starts: Vec<usize>,
    /// The byte offset in the failed source of each unescaped `{m` of the text, where the text could be placed.
    spelled: Option<HashMap<usize, usize>>,
}

impl<'c, 't> Chain<'c, 't> {
    fn new(w: &'c Writer<'t>, failed: &'c Check<'t>, node: N<'t>, mark: u8) -> Self {
        Self {
            w,
            failed,
            node,
            mark,
            starts: Vec::new(),
            spelled: None,
        }
    }

    fn walk(&mut self, openers: &mut ParsedOpeners, later: &mut Vec<(N<'t>, usize)>) {
        let mut starts = std::mem::take(&mut self.starts);
        starts.sort_unstable();
        let mut reach = None;
        for at in starts {
            if reach.is_none_or(|r| at + 2 > r) {
                reach = Some(self.scan(at + 2, openers, later));
            }
        }
    }

    fn escaped(&self, at: usize) -> bool {
        is_escaped(self.w, self.failed, self.node, at)
    }

    /// Escapes the closers from `from` on up to the first opening `{m`; returns where the scan stopped.
    fn scan(
        &mut self,
        from: usize,
        openers: &mut ParsedOpeners,
        later: &mut Vec<(N<'t>, usize)>,
    ) -> usize {
        let b = text(self.node).as_bytes();
        let mark = self.mark;
        let mut k = from;
        while k + 1 < b.len() {
            let pair = (b.get(k).copied(), b.get(k + 1).copied());
            if pair == (Some(b'{'), Some(mark)) && !self.escaped(k) {
                if self.opens(k, openers) {
                    return k;
                }
                // C2-I-061: a closer glued to an opener that forms nothing is text.
                let glued = b.get(k + 2) == Some(&mark) && b.get(k + 3) == Some(&b'}');
                k += if glued && !self.escaped(k + 2) { 4 } else { 2 };
            } else if pair == (Some(mark), Some(b'}')) {
                if !self.escaped(k) {
                    later.push((self.node, k));
                }
                k += 2;
            } else {
                k += 1;
            }
        }
        b.len()
    }

    /// Whether the `{m` at `at` opens a node in the failed parse; true where its place there is not known.
    fn opens(&mut self, at: usize, openers: &mut ParsedOpeners) -> bool {
        let spelled = self
            .spelled
            .get_or_insert_with(|| spell(self.w, self.failed, self.node, self.mark));
        spelled
            .get(&at)
            .is_none_or(|&byte| openers.opens_at(self.mark, byte))
    }
}

/// The byte in the failed source of each `{m` of the text `node`, where the text was written as spelled there.
fn spell(w: &Writer<'_>, failed: &Check<'_>, node: N<'_>, mark: u8) -> HashMap<usize, usize> {
    let mut spelled = HashMap::new();
    let (Some(&(start, flags)), Some(source)) =
        (failed.text_starts.get(&id(node)), failed.source.as_deref())
    else {
        return spelled;
    };
    let source = source.as_bytes();
    let b = text(node).as_bytes();
    let slashes = escape_offsets(w, node, flags);
    let mut before = 0;
    for k in 0..b.len().saturating_sub(1) {
        while slashes.get(before).is_some_and(|&s| s <= k) {
            before += 1;
        }
        if b.get(k) != Some(&b'{') || b.get(k + 1) != Some(&mark) {
            continue;
        }
        let byte = start + k + before;
        if source.get(byte) == Some(&b'{') && source.get(byte + 1) == Some(&mark) {
            spelled.insert(k, byte);
        }
    }
    spelled
}

/// The start bytes of the braced nodes of the failed parse, by mark, read once per round.
struct ParsedOpeners<'p> {
    parsed: Option<V<'p>>,
    starts: Option<HashSet<(u8, usize)>>,
}

impl<'p> ParsedOpeners<'p> {
    const fn new(parsed: Option<V<'p>>) -> Self {
        Self {
            parsed,
            starts: None,
        }
    }

    /// Whether a node of `mark` starts at `byte`; true without a parse to read.
    fn opens_at(&mut self, mark: u8, byte: usize) -> bool {
        let Some(parsed) = self.parsed else {
            return true;
        };
        self.starts
            .get_or_insert_with(|| collect(parsed))
            .contains(&(mark, byte))
    }
}

fn collect(parsed: V<'_>) -> HashSet<(u8, usize)> {
    let mut starts = HashSet::new();
    let mut pending: Vec<V<'_>> = Vec::new();
    for_each_slot(parsed, false, &mut |slot, _, _| pending.extend(slot.iter()));
    while let Some(node) = pending.pop() {
        if let (Some(mark), Some((start, _))) =
            (closing_mark(super::super::node::kind(node)), span(node))
        {
            starts.insert((mark, start));
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    starts
}
