//! C2-I-089: what the passes of `scan.rs` settle of the notes. Inside a note that closes a caret
//! pair is an ordinary bracket. The notes that close while every caret pair opens are tried first;
//! one that closed only because a caret pair in it opened, or never, is text.
use super::note_record::{BracketReading, NoteRecord};
use crate::hash::{AddrMap, AddrSet};

/// The bytes the notes of one content may be read on their own: this many, and this many times its
/// length.
const FREE_OWN: usize = 1 << 16;
const READS_OWN: usize = 8;

/// What is left of them.
#[derive(Clone, Copy, Default)]
pub(super) struct OwnReads {
    left: usize,
    half: usize,
}

impl OwnReads {
    pub(super) const fn new(length: usize) -> Self {
        let left = FREE_OWN + READS_OWN * length;
        Self { left, half: left / 2 }
    }

    pub(super) const fn spend(&mut self, bytes: usize) {
        self.left = self.left.saturating_sub(bytes);
    }

    pub(super) fn max(self, other: Self) -> Self {
        if self.left < other.left { other } else { self }
    }

    /// How much was spent since there was as much left as in `before`.
    pub(super) const fn spent_since(self, before: Self) -> usize {
        before.left.saturating_sub(self.left)
    }

    pub(super) const fn is_spent(self) -> bool {
        self.left == 0
    }

    pub(super) const fn is_half_spent(self) -> bool {
        self.left <= self.half
    }
}

struct TextNote {
    start: usize,
    /// The end of the span in which its caret pairs are ordinary; `None` where it never closed.
    end: Option<usize>,
    /// The furthest end of the spans up to this one.
    reach: usize,
}

/// Notes that are text, in source order.
#[derive(Default)]
struct TextNotes(Vec<TextNote>);

impl TextNotes {
    fn push(&mut self, start: usize, end: Option<usize>) {
        let reach = self.0.last().map_or(0, |note| note.reach).max(end.unwrap_or(0));
        self.0.push(TextNote { start, end, reach });
    }

    fn get(&self, start: usize) -> Option<&TextNote> {
        // Most places stand behind all of them.
        if self.0.last()?.start < start {
            return None;
        }
        let number = self.0.binary_search_by_key(&start, |note| note.start).ok()?;
        self.0.get(number)
    }

    /// Whether `at` stands inside a span.
    fn covers(&self, at: usize) -> bool {
        if self.0.last().is_none_or(|note| note.reach <= at) {
            return false;
        }
        let behind = self.0.partition_point(|note| note.start < at);
        let last = behind.checked_sub(1).and_then(|number| self.0.get(number));
        last.is_some_and(|note| note.reach > at)
    }
}

/// How a pass reads the `^[` of a settled note.
pub(super) enum TextForm {
    /// It never closed: it keeps the depth entry it took when it was pushed (C2-I-118).
    Unclosed,
    Closed,
}

/// The notes the passes over one content settled.
#[derive(Default)]
pub(super) struct Notes {
    /// The notes that may close, with their end once they have; `None` in the first pass, in which
    /// every caret pair opens.
    candidates: Option<AddrMap<usize, Option<usize>>>,
    /// Those of the passes before, and those of the current one.
    texts: TextNotes,
    added: TextNotes,
    /// The notes an atom hid from the first pass that stay open as a later one reads them.
    unclosed: AddrSet<usize>,
    pub(super) record: NoteRecord,
    pub(super) own: OwnReads,
    /// Whether the last pass is only read once more, so that nothing is left to settle.
    replays: bool,
    /// How far a note reaches that closes only as a pass reads ahead: what is settled up to there may
    /// open it again.
    pub(super) hidden_to: usize,
    /// Whether a hidden note is read ahead of the pass, which settles nothing: the pass settles
    /// the notes in source order.
    pub(super) ahead: bool,
}

/// What one pass read of the notes.
#[derive(Default)]
pub(super) struct PassNotes {
    /// Every note opened in this pass in source order, with its end when it closed.
    pub(super) read: Vec<(usize, Option<usize>)>,
    pub(super) caret_in_note: bool,
    /// Whether a note closed with a caret pair inside that opened.
    pub(super) nested: bool,
    /// Whether a `%%` behind a note that the pass read as text may still close it. Only a pass in parts
    /// that may end in notes asks.
    pub(super) may_close: bool,
    /// What the note that stayed open reads.
    pub(super) reading: Option<BracketReading>,
}

impl Notes {
    pub(super) fn new(own: OwnReads) -> Self {
        Self {
            own,
            ..Self::default()
        }
    }

    /// For passes in parts that may end in notes, which go by what earlier reads recorded. `candidates`
    /// is `None` for a pass in which every caret pair opens.
    pub(super) fn in_part(candidates: Option<AddrMap<usize, Option<usize>>>, record: NoteRecord, own: OwnReads) -> Self {
        Self { candidates, record, own, ..Self::default() }
    }

    pub(super) const fn candidates(&mut self) -> Option<&mut AddrMap<usize, Option<usize>>> {
        self.candidates.as_mut()
    }

    /// The notes that are text, each with the end of its span.
    pub(super) fn texts(&self) -> impl DoubleEndedIterator<Item = (usize, Option<usize>)> + '_ {
        self.texts.0.iter().map(|note| (note.start, note.end))
    }

    pub(super) const fn is_first_pass(&self) -> bool {
        self.candidates.is_none()
    }

    pub(super) fn may_close(&self, start: usize) -> bool {
        self.candidates.as_ref().is_some_and(|notes| notes.contains_key(&start))
    }

    /// Whether the record may tell of the note at `start`.
    pub(super) fn can_settle(&self, start: usize) -> bool {
        !self.replays
            && !self.record.is_empty()
            && self.may_close(start)
            && self.text_form(start).is_none()
            && !self.covers(start)
    }

    pub(super) fn text_form(&self, start: usize) -> Option<TextForm> {
        let note = self.texts.get(start).or_else(|| self.added.get(start))?;
        Some(note.end.map_or(TextForm::Unclosed, |_| TextForm::Closed))
    }

    /// Whether the caret pair at `at` stands in the span of a note that is text.
    pub(super) fn covers(&self, at: usize) -> bool {
        self.texts.covers(at) || self.added.covers(at)
    }

    /// The start and the end of the last `most` notes in front of `at` that are text though they
    /// closed once, in source order.
    pub(super) fn closed_texts(&self, at: usize, most: usize) -> Vec<(usize, usize)> {
        let near = [&self.texts, &self.added].into_iter().flat_map(|notes| {
            let behind = notes.0.partition_point(|note| note.start < at);
            notes.0.iter().take(behind).rev().take(most)
        });
        let mut closed: Vec<_> = near.filter_map(|note| Some((note.start, note.end?))).collect();
        closed.sort_unstable();
        closed.split_off(closed.len().saturating_sub(most))
    }

    /// Whether no pass read the note at `start` so far: an atom hid it from the first one, in which
    /// every caret pair opens.
    pub(super) fn is_hidden(&self, start: usize) -> bool {
        !self.replays
            && self.candidates.as_ref().is_some_and(|notes| !notes.contains_key(&start))
            && !self.unclosed.contains(&start)
            && self.text_form(start).is_none()
            && !self.covers(start)
    }

    /// The hidden note at `start` closed in front of `end` as the pass reads it, or never.
    pub(super) fn found_hidden(&mut self, start: usize, end: Option<usize>) {
        match (&mut self.candidates, end) {
            (Some(notes), Some(close)) => {
                notes.insert(start, end);
                self.hidden_to = self.hidden_to.max(close);
            }
            _ => {
                self.unclosed.insert(start);
            }
        }
    }

    /// The note at `start` does not close. A pass tells so in source order.
    pub(super) fn keep_as_text(&mut self, start: usize) {
        let end = self.candidates.as_mut().and_then(|notes| notes.remove(&start)).flatten();
        self.added.push(start, end);
    }

    /// Takes what a pass read; returns whether the next pass reads otherwise.
    pub(super) fn narrow(&mut self, pass: &mut PassNotes, text: &str) -> bool {
        let Some(candidates) = &mut self.candidates else {
            if pass.caret_in_note {
                self.candidates = Some(pass.read.iter().copied().collect());
            }
            return pass.caret_in_note;
        };
        let mut changed = false;
        let mut failed = Vec::new();
        for &(start, end) in &pass.read {
            match (candidates.get_mut(&start), end) {
                (Some(before), Some(_)) => *before = before.or(end),
                (Some(_), None) => failed.push(start),
                (None, Some(_)) => {
                    candidates.insert(start, end);
                    changed = true;
                }
                (None, None) => {}
            }
        }
        changed |= !failed.is_empty();
        self.settle(&failed);
        if let Some(reading) = pass.reading.take() {
            self.record.finish(reading, text);
        }
        changed
    }

    /// Ends a pass that left the notes at `failed` open.
    fn settle(&mut self, failed: &[usize]) {
        let mut all: Vec<_> = std::mem::take(&mut self.texts).0;
        all.append(&mut self.added.0);
        for start in failed {
            self.keep_as_text(*start);
        }
        all.append(&mut self.added.0);
        all.sort_by_key(|note| note.start);
        for note in all {
            self.texts.push(note.start, note.end);
        }
    }

    /// The next pass reads as the last one did.
    pub(super) const fn replay(&mut self) {
        self.replays = true;
    }
}

#[cfg(test)]
mod tests {
    use super::TextNotes;

    /// The spans may nest, touch and stay open.
    #[test]
    fn text_notes_answer_for_each_place_as_a_look_at_all_of_them() {
        let ends = [None, Some(2), Some(5), Some(9)];
        let mut four = vec![Vec::new()];
        for start in [0, 2, 4, 6] {
            four = four
                .iter()
                .flat_map(|spans: &Vec<(usize, Option<usize>)>| {
                    ends.map(|len| [spans.as_slice(), &[(start, len.map(|len| start + len))]].concat())
                })
                .collect();
        }
        for spans in four {
            let mut notes = TextNotes::default();
            let mut pushed = Vec::new();
            for (start, end) in spans {
                notes.push(start, end);
                pushed.push((start, end));
                for at in 0..20 {
                    let covered = pushed.iter().any(|&(start, end)| start < at && end > Some(at));
                    assert_eq!(notes.covers(at), covered, "{pushed:?} at {at}");
                    let found = notes.get(at).map(|note| (note.start, note.end));
                    let expected = pushed.iter().copied().find(|note| note.0 == at);
                    assert_eq!(found, expected, "{pushed:?} at {at}");
                }
            }
        }
    }
}
