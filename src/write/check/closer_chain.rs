//! C2-W-088: the chain of later braced closers that one repeated round of the kind rescue escapes (carve#8014,
//! carve#8023).

use super::super::inline::{IN_CELL, escape_offsets};
use super::super::node::{N, for_each_slot, id, kind, span, text};
use super::super::state::Writer;
use super::{Check, closing_mark, is_escaped};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::view::V;
use crate::write::grammar::{self, byte};
use std::collections::{HashMap, HashSet};

/// Behind an escaped braced closer `m}`, later direct text children of that node can end it early in turn.
/// One round escapes their chain up to the first `{m` that opens a node in the failed parse `parsed`.
pub(in crate::write) fn later_closers<'t>(
    w: &Writer<'t>,
    failed: &Check<'t>,
    parsed: Option<V<'_>>,
    group: Arr<'t>,
) -> Vec<(N<'t>, usize)> {
    let mut walk = CloserWalk::new(w, failed, parsed, group);
    walk.owned(group);
    walk.unowned();
    walk.later
}

struct CloserWalk<'c, 't, 'p> {
    w: &'c Writer<'t>,
    failed: &'c Check<'t>,
    starts: HashMap<(usize, u8), Vec<usize>>,
    claimed: HashSet<(usize, usize)>,
    openers: ParsedOpeners<'p>,
    locator: TextLocator<'c, 't>,
    later: Vec<(N<'t>, usize)>,
}

impl<'c, 't, 'p> CloserWalk<'c, 't, 'p> {
    fn new(
        w: &'c Writer<'t>,
        failed: &'c Check<'t>,
        parsed: Option<V<'p>>,
        group: Arr<'t>,
    ) -> Self {
        let mut starts: HashMap<(usize, u8), Vec<usize>> = HashMap::new();
        for &(node, at) in &failed.escapes {
            let bytes = text(node).as_bytes();
            if let Some(&mark) = bytes.get(at).filter(|m| grammar::is_braced_mark(**m))
                && bytes.get(at + 1) == Some(&byte::RBRACE)
            {
                starts.entry((id(node), mark)).or_default().push(at);
            }
        }
        Self {
            w,
            failed,
            starts,
            claimed: HashSet::new(),
            openers: ParsedOpeners::new(parsed),
            locator: TextLocator::new(w, failed, group, parsed),
            later: Vec::new(),
        }
    }

    /// Direct text children of one node share a closer chain across inline siblings.
    fn owned(&mut self, group: Arr<'t>) {
        let mut pending: Vec<_> = group.iter().collect();
        while let Some(owner) = pending.pop() {
            let mark = closing_mark(kind(owner)).filter(|&m| grammar::is_braced_mark(m));
            let mut children = Vec::new();
            for_each_slot(owner, true, &mut |slot, _, _| children.extend(slot.iter()));
            let mut active = false;
            for child in children {
                if kind(child) != NodeKind::Text {
                    pending.push(child);
                    continue;
                }
                let Some(mark) = mark else {
                    continue;
                };
                let offsets = self.starts.remove(&(id(child), mark)).unwrap_or_default();
                self.claimed
                    .extend(offsets.iter().map(|&at| (id(child), at)));
                if !active && offsets.is_empty() {
                    continue;
                }
                let mut chain = Chain::new(self.w, self.failed, child, mark);
                chain.starts = offsets;
                active = chain.walk(
                    &mut self.openers,
                    &mut self.locator,
                    &mut self.later,
                    active,
                );
            }
        }
    }

    fn unowned(&mut self) {
        let mut chains: Vec<Chain<'_, 't>> = Vec::new();
        let mut by_text: HashMap<(usize, u8), usize> = HashMap::new();
        for &(node, at) in &self.failed.escapes {
            if !self.failed.closers.contains(&(id(node), at))
                || self.claimed.contains(&(id(node), at))
            {
                continue;
            }
            let bytes = text(node).as_bytes();
            let Some(&mark) = bytes.get(at).filter(|m| grammar::is_braced_mark(**m)) else {
                continue;
            };
            if bytes.get(at + 1) != Some(&byte::RBRACE) {
                continue;
            }
            let slot = *by_text.entry((id(node), mark)).or_insert_with(|| {
                chains.push(Chain::new(self.w, self.failed, node, mark));
                chains.len() - 1
            });
            if let Some(chain) = chains.get_mut(slot) {
                chain.starts.push(at);
            }
        }
        for chain in &mut chains {
            chain.walk(&mut self.openers, &mut self.locator, &mut self.later, false);
        }
    }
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

    fn walk(
        &mut self,
        openers: &mut ParsedOpeners,
        locator: &mut TextLocator<'_, 't>,
        later: &mut Vec<(N<'t>, usize)>,
        active: bool,
    ) -> bool {
        let mut starts = std::mem::take(&mut self.starts);
        starts.sort_unstable();
        let mut reach = active.then(|| self.scan(0, openers, locator, later));
        for at in starts {
            if reach.is_none_or(|r| at + 2 > r) {
                reach = Some(self.scan(at + 2, openers, locator, later));
            }
        }
        reach == Some(text(self.node).len())
    }

    fn escaped(&self, at: usize) -> bool {
        is_escaped(self.w, self.failed, self.node, at)
    }

    /// Escapes the closers from `from` on up to the first opening `{m`; returns where the scan stopped.
    fn scan(
        &mut self,
        from: usize,
        openers: &mut ParsedOpeners,
        locator: &mut TextLocator<'_, 't>,
        later: &mut Vec<(N<'t>, usize)>,
    ) -> usize {
        let b = text(self.node).as_bytes();
        let mark = self.mark;
        let mut k = from;
        while k + 1 < b.len() {
            let pair = (b.get(k).copied(), b.get(k + 1).copied());
            if pair == (Some(byte::LBRACE), Some(mark)) && !self.escaped(k) {
                if self.opens(k, openers, locator) {
                    return k;
                }
                // C2-I-061: a closer glued to an opener that forms nothing is text.
                let glued = grammar::SKIP_EMPTY_PAIR
                    && b.get(k + 2) == Some(&mark)
                    && b.get(k + 3) == Some(&byte::RBRACE);
                k += if glued && !self.escaped(k + 2) { 4 } else { 2 };
            } else if pair == (Some(mark), Some(byte::RBRACE)) {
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
    fn opens(
        &mut self,
        at: usize,
        openers: &mut ParsedOpeners,
        locator: &mut TextLocator<'_, 't>,
    ) -> bool {
        let spelled = self
            .spelled
            .get_or_insert_with(|| spell(self.w, self.failed, self.node, self.mark, locator));
        spelled
            .get(&at)
            .is_none_or(|&byte| openers.opens_at(self.mark, byte))
    }
}

/// The byte in the failed source of each `{m` of the text `node`, where the text was written as spelled there.
fn spell<'t>(
    w: &Writer<'t>,
    failed: &Check<'t>,
    node: N<'t>,
    mark: u8,
    locator: &mut TextLocator<'_, 't>,
) -> HashMap<usize, usize> {
    let mut spelled = HashMap::new();
    let (Some((start, flags)), Some(source)) = (
        failed
            .text_starts
            .get(&id(node))
            .copied()
            .or_else(|| locator.start(node)),
        failed.source.as_deref(),
    ) else {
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
        if b.get(k) != Some(&byte::LBRACE) || b.get(k + 1) != Some(&mark) {
            continue;
        }
        let byte = start + k + before;
        if source.get(byte) == Some(&byte::LBRACE) && source.get(byte + 1) == Some(&mark) {
            spelled.insert(k, byte);
        }
    }
    spelled
}

/// Locate text that the failed comparison did not visit, only when it has a possible opener.
struct TextLocator<'c, 't> {
    w: &'c Writer<'t>,
    failed: &'c Check<'t>,
    group: Vec<N<'t>>,
    inert: Vec<(usize, usize)>,
    starts: Option<HashMap<usize, (usize, u32)>>,
}

impl<'c, 't> TextLocator<'c, 't> {
    fn new(
        w: &'c Writer<'t>,
        failed: &'c Check<'t>,
        group: Arr<'t>,
        parsed: Option<V<'_>>,
    ) -> Self {
        let inert = parsed.map_or_else(Vec::new, inert_ranges);
        Self {
            w,
            failed,
            group: group.iter().collect(),
            inert,
            starts: None,
        }
    }

    fn start(&mut self, node: N<'t>) -> Option<(usize, u32)> {
        if self.starts.is_none() {
            self.locate();
        }
        self.starts.as_ref()?.get(&id(node)).copied()
    }

    fn locate(&mut self) {
        let source = self.failed.source.as_deref().unwrap_or("");
        let mut starts = HashMap::new();
        let mut pending: Vec<_> = self.group.iter().rev().map(|&n| (n, false)).collect();
        let mut cursor = 0;
        while let Some((node, in_cell)) = pending.pop() {
            if kind(node) != NodeKind::Text {
                let mut children = Vec::new();
                for_each_slot(node, true, &mut |slot, _, _| children.extend(slot.iter()));
                pending.extend(
                    children
                        .into_iter()
                        .rev()
                        .map(|child| (child, in_cell || kind(node) == NodeKind::TableCell)),
                );
                continue;
            }
            let flags = if in_cell { IN_CELL } else { 0 };
            let value = text(node);
            let escapes = escape_offsets(self.w, node, flags);
            let mut written = String::with_capacity(value.len() + escapes.len());
            let mut from = 0;
            for &at in &escapes {
                if at < from || at >= value.len() || !value.is_char_boundary(at) {
                    continue;
                }
                written.push_str(&value[from..at]);
                written.push('\\');
                from = at;
            }
            written.push_str(&value[from..]);
            let found = next_text_place(source, &written, cursor, &self.inert)
                .map(|at| (at, written.len()))
                .or_else(|| {
                    next_text_place(source, value, cursor, &self.inert).map(|at| (at, value.len()))
                });
            if let Some((start, len)) = found {
                starts.insert(id(node), (start, flags));
                cursor = start + len;
            }
        }
        self.starts = Some(starts);
    }
}

fn inert_ranges(parsed: V<'_>) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut pending = vec![parsed];
    while let Some(node) = pending.pop() {
        if matches!(
            kind(node),
            NodeKind::Code | NodeKind::LiteralInline | NodeKind::Math
        ) && let Some(range) = span(node)
        {
            ranges.push(range);
            continue;
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    ranges.sort_unstable_by_key(|range| range.0);
    ranges
}

fn next_text_place(
    source: &str,
    value: &str,
    cursor: usize,
    inert: &[(usize, usize)],
) -> Option<usize> {
    if value.is_empty() {
        return Some(cursor);
    }
    let mut first = None;
    for (offset, _) in source.get(cursor..)?.match_indices(value) {
        let at = cursor + offset;
        first.get_or_insert(at);
        let before = inert.partition_point(|&(start, _)| start <= at);
        if before
            .checked_sub(1)
            .and_then(|index| inert.get(index))
            .is_none_or(|&(_, end)| at >= end)
        {
            return Some(at);
        }
    }
    first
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
