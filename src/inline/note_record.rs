//! C2-I-089 with C2-I-118: the brackets read behind the notes that stay open. Inside a note that
//! closes each caret pair is an ordinary bracket, as it is inside every later note read on its own.
//! So the brackets behind one open note tell of each later note whether it closes, and one more
//! pass settles all of them.
use std::collections::VecDeque;

/// Notes may read what follows in more than one way: an atom that starts in one of them may hide a
/// bracket of the next.
const MOST_READINGS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Opens,
    Closes,
}

/// How the depth moves over the brackets from one place on.
#[derive(Clone, Copy, Default)]
struct Course {
    /// How far it falls below where it starts.
    below: usize,
    /// How far it falls from its highest point behind the first bracket.
    fall: usize,
}

struct Row {
    at: usize,
    step: Step,
    /// How many brackets stood above the last open one of an extension, when one was open.
    above_extension: Option<usize>,
    /// From this bracket on, once the reading has ended.
    course: Course,
}

/// The brackets that were read from the `[` of a note on, those that found no room included.
pub(super) struct BracketReading {
    rows: Vec<Row>,
    /// The reading holds from this offset on.
    holds_from: usize,
    /// Behind the last bracket.
    rest: Course,
    /// The places of the open extension brackets on the bracket stack.
    extensions: Vec<usize>,
    /// The delimiters that were open where the note opened.
    delimiters_in_front: usize,
    /// The most delimiters that were open at once behind it, which take room from the brackets.
    delimiters: usize,
    /// The delimiters that found no room. A later note may have it.
    refused: usize,
    /// Whether an extension found no room.
    refused_extension: bool,
    /// Whether a later closer took a tail that holds a form. In a later note that closer may be the
    /// one of the extension, which takes none.
    tail_in_doubt: bool,
    /// The last closer that took such a tail.
    last_tail: Option<usize>,
}

impl BracketReading {
    pub(super) fn new(note_bracket: usize, delimiters_in_front: usize) -> Self {
        let mut reading = Self {
            rows: Vec::new(),
            holds_from: 0,
            rest: Course::default(),
            extensions: Vec::new(),
            delimiters_in_front,
            delimiters: 0,
            refused: 0,
            refused_extension: false,
            tail_in_doubt: false,
            last_tail: None,
        };
        reading.write(note_bracket, Step::Opens, 0);
        reading
    }

    fn write(&mut self, at: usize, step: Step, open: usize) {
        let above_extension = self.extensions.last().map(|place| open.saturating_sub(place + 1));
        self.rows.push(Row {
            at,
            step,
            above_extension,
            course: Course::default(),
        });
    }

    /// An opener was read above `open` brackets, with room for it or not.
    pub(super) fn open(&mut self, at: usize, open: usize) {
        self.write(at, Step::Opens, open);
    }

    /// The bracket that opened last is one of an extension, at `place` on the bracket stack.
    pub(super) fn open_extension(&mut self, place: usize) {
        self.extensions.push(place);
    }

    /// The bracket at `place` on the stack closed.
    pub(super) fn close(&mut self, at: usize, place: usize) {
        self.write(at, Step::Closes, place + 1);
        self.extensions.pop_if(|last| *last == place);
    }

    /// The closer at `at` took a tail that holds more than plain text.
    pub(super) const fn tail(&mut self, at: usize) {
        self.last_tail = Some(at);
        self.tail_in_doubt |= self.refused_extension;
    }

    /// A delimiter opened, and `open` of them are open.
    pub(super) fn delimiter(&mut self, open: usize) {
        self.delimiters = self.delimiters.max(open.saturating_sub(self.delimiters_in_front));
    }

    pub(super) const fn refuse_delimiter(&mut self) {
        self.refused += 1;
    }

    pub(super) const fn refuse_extension(&mut self) {
        self.refused_extension = true;
    }

    /// The number of the bracket at `at`.
    fn number(&self, at: usize) -> Option<usize> {
        if at < self.holds_from {
            return None;
        }
        self.rows.binary_search_by_key(&at, |row| row.at).ok()
    }

    /// The reading ends: behind it the depth moves as `rest` tells.
    fn end(&mut self, rest: Course) {
        self.rest = rest;
        let mut behind = rest;
        for row in self.rows.iter_mut().rev() {
            row.course.fall = behind.fall.max(behind.below);
            row.course.below = match row.step {
                Step::Opens => behind.below.saturating_sub(1),
                Step::Closes => behind.below + 1,
            };
            behind = row.course;
        }
    }

    /// Goes on like `rest` from its bracket at `at` on.
    fn join(&mut self, rest: &Self, at: usize) {
        self.delimiters = self.delimiters.max(rest.delimiters);
        self.refused += rest.refused;
        self.tail_in_doubt |= rest.tail_in_doubt || self.refused_extension && rest.last_tail >= Some(at);
        self.refused_extension |= rest.refused_extension;
        self.last_tail = self.last_tail.max(rest.last_tail);
        let row = rest.number(at).and_then(|number| rest.rows.get(number));
        self.end(row.map_or(rest.rest, |row| row.course));
    }

    /// Whether another reading with `open` brackets behind its note, none of an extension, goes on
    /// like this one from the bracket at `at` until its note closes. The closer of an extension
    /// takes no link tail, so none may close here either.
    fn goes_on_from(&self, at: usize, open: usize) -> bool {
        let row = self.number(at).and_then(|number| self.rows.get(number));
        row.is_some_and(|row| row.above_extension.is_none_or(|above| above >= open))
    }

    /// See `NoteRecord::closes`; `None` too where the reading holds no such note.
    fn closes(&self, note_bracket: usize, room: usize, likely: bool) -> Option<bool> {
        if self.tail_in_doubt {
            return None;
        }
        let number = self.number(note_bracket)?;
        let behind = self.rows.get(number + 1).map_or(self.rest, |row| row.course);
        let fall = behind.fall.max(behind.below);
        if behind.below > 0 || fall >= room {
            return Some(true);
        }
        let refused = if likely { 0 } else { self.refused };
        (fall + self.delimiters + refused < room).then_some(false)
    }
}

/// Where a reading ahead of the pass ended while its note was open.
pub(super) enum Ahead {
    Closed,
    /// At the end of the content.
    Open(BracketReading),
    /// Where a reading of the record goes on alike: its number and the offset.
    Meets(BracketReading, usize, usize),
}

#[derive(Default)]
pub(super) struct NoteRecord {
    /// The readings up to the end of the content.
    whole: VecDeque<BracketReading>,
    /// The last reading that met one of them.
    joined: Option<BracketReading>,
}

impl NoteRecord {
    /// The content reads as it did from `at` on.
    pub(super) fn hold_from(&mut self, at: usize) {
        for reading in self.joined.iter_mut().chain(&mut self.whole) {
            reading.holds_from = reading.holds_from.max(at);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.whole.is_empty()
    }

    /// The note of `reading` stayed open to the end of the content.
    pub(super) fn finish(&mut self, mut reading: BracketReading) {
        reading.end(Course::default());
        if self.whole.len() == MOST_READINGS {
            self.whole.pop_front();
        }
        self.whole.push_back(reading);
    }

    /// The number of a reading that goes on from `at` like `reading` with `open` brackets behind
    /// its note.
    pub(super) fn meeting(&self, reading: &BracketReading, at: usize, open: usize) -> Option<usize> {
        if !reading.extensions.is_empty() {
            return None;
        }
        self.whole.iter().position(|whole| whole.goes_on_from(at, open))
    }

    /// Takes over what was read ahead of a note; returns whether the note closes where that tells.
    pub(super) fn learn(&mut self, ahead: Ahead) -> Option<bool> {
        match ahead {
            Ahead::Closed => Some(true),
            Ahead::Open(reading) => {
                self.finish(reading);
                Some(false)
            }
            Ahead::Meets(mut reading, number, at) => {
                if let Some(rest) = self.whole.get(number) {
                    reading.join(rest, at);
                    self.joined = Some(reading);
                }
                None
            }
        }
    }

    /// Whether the note at `start` closes when `room` more entries may be open, itself included, or
    /// `None` where only reading it tells. Past the room an opener is text and its closer pops one
    /// in front of it, so a fall by the whole room from any later point closes the note too. A
    /// `likely` answer leaves out the delimiters that found no room.
    pub(super) fn closes(&self, start: usize, room: usize, likely: bool) -> Option<bool> {
        let bracket = start + 1;
        self.joined
            .iter()
            .chain(&self.whole)
            .find(|reading| reading.number(bracket).is_some())
            .and_then(|reading| reading.closes(bracket, room, likely))
    }
}
