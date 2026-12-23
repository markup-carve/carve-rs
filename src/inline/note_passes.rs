//! C2-I-089 with C2-I-118: what the note passes of `scan.rs` carry from one
//! pass to the next, and the own readings of swallowed notes past the cap.
use super::scan::MAX_PASSES;
use crate::hash::{AddrMap, AddrSet};
use std::collections::VecDeque;

/// How the passes settle the notes of one content.
#[derive(Clone, Copy)]
struct Mode {
    /// Every note is a candidate until a pass leaves it open.
    group: bool,
    /// The outermost open note is retried first. That may take a pass per note and one for the
    /// images, so more notes than fit the pass bound are retried together.
    ordered: bool,
    capped_image: bool,
}

impl Mode {
    fn of(pass: &PassNotes, text: &str) -> Self {
        let closed = !pass.caret_closed.is_empty() || !pass.closed.is_empty();
        let group = if pass.capped_image {
            closed
        } else {
            !pass.read.is_empty() && text.contains("%%")
        };
        let open = pass.caret_unclosed.len() + pass.unclosed.len();
        Self {
            group,
            ordered: group || pass.capped_image && open == MAX_PASSES / 2,
            capped_image: pass.capped_image,
        }
    }
}

/// C2-I-089: the notes the passes settled.
#[derive(Default, Clone)]
pub(super) struct Notes {
    /// `None` until a pass reads a caret pair inside an open note.
    mode: Option<Mode>,
    /// Starts of notes that closed with a caret pair inside, and their end.
    pub(super) demote: AddrMap<usize, usize>,
    /// Failed notes being retried, rather than notes that closed in the
    /// opener-first pass and therefore may need the tie-break.
    pub(super) retry: AddrSet<usize>,
    /// A failed retry must not be attempted again on a later pass.
    pub(super) settled: AddrSet<usize>,
    /// Starts of `^[` that close only when a caret pair inside opens: text,
    /// and caret pairs before the end open nothing.
    pub(super) tie: AddrMap<usize, usize>,
    /// Notes that closed with no caret pair inside, and their end. Swallowed
    /// by a demoting note, each is read on its own (`OwnReads`).
    pub(super) closed: AddrMap<usize, usize>,
    /// A pass has read a caret pair inside a note.
    pub(super) narrowed: bool,
    /// Notes released from a capped-image retry batch may be retried once
    /// they become visible under their own reading.
    released: Vec<(usize, usize)>,
    /// Ordered capped-image reads keep each note's last known closing span.
    ordered_started: bool,
    pub(super) candidates: AddrMap<usize, Option<usize>>,
}

/// What one pass read of the notes.
#[derive(Default)]
pub(super) struct PassNotes {
    /// An image opener refused at the depth cap can change which note closes
    /// when its later line comment is read.
    pub(super) capped_image: bool,
    /// `(start, end)` of notes that closed with a caret pair inside that opened.
    pub(super) caret_closed: Vec<(usize, usize)>,
    /// A note left open while a caret pair inside it opened. Retry it with
    /// those pairs ordinary before deciding it is text.
    pub(super) caret_unclosed: Vec<(usize, usize)>,
    /// A note left open with no caret pair inside that opened.
    pub(super) unclosed: Vec<(usize, usize)>,
    /// Starts of demoting notes that did not close.
    pub(super) failed: Vec<usize>,
    /// `(start, end)` of notes that closed with no caret pair inside.
    pub(super) closed: Vec<(usize, usize)>,
    /// Every note opened in this pass, with its closer when it found one.
    pub(super) read: AddrMap<usize, Option<usize>>,
    /// Candidate notes whose caret was swallowed by an enclosing note.
    pub(super) swallowed: Vec<usize>,
}

impl Notes {
    /// Every `^[` of `text` settled as text.
    pub(super) fn all_text(text: &str) -> Self {
        Self {
            settled: text.match_indices("^[").map(|(at, _)| at).collect(),
            ..Self::default()
        }
    }

    pub(super) fn probes(&self, start: usize) -> bool {
        self.demote.contains_key(&start)
            || self.closed.contains_key(&start)
            || self.candidates.contains_key(&start)
    }

    pub(super) fn demotes(&self, start: usize) -> bool {
        self.demote.contains_key(&start) || self.candidates.contains_key(&start)
    }

    fn update_candidates(&mut self, read: AddrMap<usize, Option<usize>>) -> bool {
        let prior = std::mem::take(&mut self.candidates);
        let mut changed = false;
        for (start, end) in prior {
            match read.get(&start) {
                Some(&None) => {
                    if let Some(end) = end {
                        self.tie.insert(start, end);
                    } else {
                        self.settled.insert(start);
                    }
                    changed = true;
                }
                Some(&Some(now)) => {
                    self.candidates.insert(start, Some(end.unwrap_or(now)));
                }
                None => {
                    self.candidates.insert(start, end);
                }
            }
        }
        for (start, end) in read {
            if end.is_some() && !self.candidates.contains_key(&start)
                && !self.tie.contains_key(&start) && !self.settled.contains(&start)
            {
                self.candidates.insert(start, end);
                changed = true;
            }
        }
        changed
    }

    fn settle_swallowed(&mut self, swallowed: Vec<usize>, failed: &[usize]) -> bool {
        let unclosed: AddrSet<usize> = failed.iter().copied().collect();
        let mut reach = 0;
        let mut changed = false;
        for start in swallowed {
            if start < reach || !unclosed.contains(&start)
                || self.tie.contains_key(&start) || self.settled.contains(&start)
            {
                continue;
            }
            let Some(end) = self.candidates.remove(&start) else { continue };
            if let Some(end) = end {
                self.tie.insert(start, end);
                reach = end;
            } else {
                self.settled.insert(start);
                reach = start + 1;
            }
            changed = true;
        }
        changed
    }

    fn narrow_ordered(&mut self, pass: PassNotes) -> bool {
        if !self.ordered_started {
            self.ordered_started = true;
            self.candidates = pass.read;
            return !self.candidates.is_empty();
        }
        let changed = self.update_candidates(pass.read);
        self.settle_swallowed(pass.swallowed, &pass.failed) || changed
    }

    /// Once a batch of outer retries has become text, later notes must be
    /// read with those outer carets ordinary before they can be retried.
    fn release_inner_retries(&mut self) {
        let Some(outer) = self.retry.iter().min().copied() else {
            return;
        };
        let inner: Vec<_> = self.retry.iter().filter(|&&start| start != outer).copied().collect();
        for start in inner {
            self.retry.remove(&start);
            if let Some(end) = self.demote.remove(&start) {
                self.released.push((start, end));
            }
        }
    }

    /// Once the last outer retry fails, the earliest released note can be
    /// retried using the end already found by its earlier own reading.
    fn promote_released(&mut self) -> bool {
        if self.released.is_empty() || !self.retry.is_empty() || !self.demote.is_empty() {
            return false;
        }
        while let Some((index, &(start, end))) = self.released.iter().enumerate().min_by_key(|(_, pair)| pair.0) {
            self.released.swap_remove(index);
            if self.closed.contains_key(&start) || self.tie.contains_key(&start) || self.settled.contains(&start) {
                continue;
            }
            self.demote.insert(start, end);
            self.retry.insert(start);
            return true;
        }
        false
    }

    /// Retry the outermost unclosed note before those it may have swallowed.
    fn retry_unclosed(&mut self, unclosed: impl Iterator<Item = (usize, usize)>, ordered: bool) -> bool {
        if ordered {
            let candidate = unclosed.filter(|(start, _)| {
                !self.demote.contains_key(start)
                    && !self.tie.contains_key(start)
                    && !self.settled.contains(start)
            }).min_by_key(|(start, _)| *start);
            if let Some((start, end)) = candidate {
                self.demote.insert(start, end);
                self.retry.insert(start);
                return true;
            }
            return false;
        }
        let mut changed = false;
        for (start, end) in unclosed {
            if !self.demote.contains_key(&start)
                && !self.tie.contains_key(&start)
                && !self.settled.contains(&start)
            {
                self.demote.insert(start, end);
                self.retry.insert(start);
                changed = true;
            }
        }
        changed
    }

    fn retry_open_notes(
        &mut self,
        caret_unclosed: Vec<(usize, usize)>,
        unclosed: Vec<(usize, usize)>,
        first: bool,
        ordered: bool,
    ) -> bool {
        if ordered && self.narrowed {
            // A capped image can expose a closer on a later pass. Settle the
            // outer note before deciding which inner caret pairs are openers.
            return self.retry_unclosed(caret_unclosed.into_iter().chain(unclosed), true);
        }
        let candidates = if first {
            caret_unclosed
        } else {
            let next = caret_unclosed
                .into_iter()
                .filter(|(start, _)| self.released.iter().any(|(released, _)| released == start))
                .min_by_key(|(start, _)| *start);
            if let Some((start, end)) = next {
                if let Some(index) = self.released.iter().position(|&(released, _)| released == start) {
                    self.released.swap_remove(index);
                }
                vec![(start, end)]
            } else {
                Vec::new()
            }
        };
        let changed = self.retry_unclosed(candidates.into_iter(), false);
        changed | (first && self.narrowed && self.retry_unclosed(unclosed.into_iter(), false))
    }

    /// Takes what a pass over `text` read; returns whether the next pass reads otherwise.
    pub(super) fn narrow(&mut self, pass: PassNotes, text: &str) -> bool {
        let mode = match self.mode {
            Some(mode) => mode,
            // C2-I-074: the passes before may read a `%%` as the alt text of an image that never
            // forms, which hides or closes notes; nothing they read of the notes is kept.
            None if pass.caret_closed.is_empty() && pass.caret_unclosed.is_empty() => return false,
            None => *self.mode.insert(Mode::of(&pass, text)),
        };
        if mode.group {
            return self.narrow_ordered(pass);
        }
        let failed_batch = mode.capped_image
            && pass.failed.len() > 1
            && pass.closed.is_empty()
            && pass.caret_closed.is_empty();
        let changed = self.narrow_retries(pass, mode.ordered);
        if failed_batch {
            self.release_inner_retries();
        }
        changed
    }

    fn narrow_retries(&mut self, pass: PassNotes, ordered: bool) -> bool {
        let first = !self.narrowed;
        self.narrowed |= !pass.caret_closed.is_empty() || !pass.caret_unclosed.is_empty();
        let mut changed = false;
        for (start, end) in pass.caret_closed {
            if !self.demote.contains_key(&start) && !self.tie.contains_key(&start) {
                self.demote.insert(start, end);
                changed = true;
            }
        }
        changed |= self.retry_open_notes(pass.caret_unclosed, pass.unclosed, first, ordered);
        for start in pass.failed {
            if let Some(end) = self.demote.remove(&start) {
                if self.retry.remove(&start) {
                    if let Some(closed_end) = self.closed.remove(&start) {
                        self.tie.insert(start, closed_end);
                    } else {
                        self.settled.insert(start);
                    }
                } else {
                    self.tie.insert(start, end);
                }
                changed = true;
            } else if let Some(end) = self.closed.remove(&start) {
                // Read on its own it stays open: text over the span it closed.
                self.tie.insert(start, end);
                changed = true;
            }
        }
        for (start, end) in pass.closed {
            if !self.tie.contains_key(&start) {
                self.closed.entry(start).or_insert(end);
            }
        }
        changed | self.promote_released()
    }
}

/// C2-I-089 with C2-I-118: the swallowed notes of the outermost demoting
/// note, each read as it would read on its own, opening where the demoting
/// note opened. The cap leaves that reading more room than the swallowed one,
/// so a closer that pops a swallowed `[` may not pop it there. Each note
/// keeps the count of brackets above its `[`; counts that meet the cap merge,
/// so the groups stay sorted (lowest first) and share one shift.
#[derive(Default)]
pub(super) struct OwnReads {
    pub(super) on: bool,
    /// Open entries below the demoting note.
    pub(super) base: usize,
    pub(super) cap: usize,
    /// `(count - shift, first, last)` of each group; members are linked in `next`.
    pub(super) groups: VecDeque<(isize, usize, usize)>,
    pub(super) shift: isize,
    pub(super) starts: Vec<usize>,
    pub(super) next: Vec<usize>,
}

impl OwnReads {
    pub(super) fn start(&mut self, base: usize, cap: usize) {
        self.on = true;
        self.base = base;
        self.cap = cap;
        self.drop_groups();
    }

    pub(super) fn drop_groups(&mut self) {
        self.groups.clear();
        self.shift = 0;
        self.starts.clear();
        self.next.clear();
    }

    /// The most brackets above a note's `[` before an opener is text.
    pub(super) fn ceiling(&self) -> isize {
        isize::try_from(self.cap.saturating_sub(self.base + 1)).unwrap_or(0)
    }

    /// Links member `id` behind the last member of a group ending at `last`.
    pub(super) fn link(&mut self, last: usize, id: usize) {
        if let Some(n) = self.next.get_mut(last) {
            *n = id;
        }
    }

    pub(super) fn add(&mut self, start: usize) {
        let id = self.starts.len();
        self.starts.push(start);
        self.next.push(usize::MAX);
        let shift = self.shift;
        match self.groups.front().copied() {
            Some((level, _, last)) if level + shift == 0 => {
                self.link(last, id);
                if let Some(g) = self.groups.front_mut() {
                    g.2 = id;
                }
            }
            _ => self.groups.push_front((-shift, id, id)),
        }
    }

    pub(super) fn open(&mut self) {
        self.shift += 1;
        let top = self.ceiling() - self.shift;
        let Some(last) = self.groups.back_mut() else {
            return;
        };
        if last.0 <= top {
            return;
        }
        last.0 = top;
        let (_, first, end) = *last;
        let n = self.groups.len();
        if let Some(&(level, _, below_last)) = n.checked_sub(2).and_then(|i| self.groups.get(i))
            && level == top
        {
            self.groups.pop_back();
            self.link(below_last, first);
            if let Some(below) = self.groups.back_mut() {
                below.2 = end;
            }
        }
    }

    pub(super) fn close(&mut self) {
        if self.groups.front().is_some_and(|g| g.0 + self.shift == 0) {
            self.groups.pop_front();
        }
        self.shift -= 1;
    }

    /// The notes whose `[` no closer popped.
    pub(super) fn unclosed(&self, out: &mut Vec<usize>) {
        for &(_, first, _) in &self.groups {
            let mut id = first;
            while let Some(&start) = self.starts.get(id) {
                out.push(start);
                id = self.next.get(id).copied().unwrap_or(usize::MAX);
            }
        }
    }
}
