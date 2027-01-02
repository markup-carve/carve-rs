//! C2-I-089 with C2-I-118: the brackets read behind the notes that stay open. Inside a note that
//! closes each caret pair is an ordinary bracket, as it is inside every later note read on its own.
//! So the brackets behind one open note tell of each later note whether it closes, and one more
//! pass settles all of them.
use detail::Joint;
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

mod detail;
mod parts;

pub(super) use detail::{BracketDetail, Origin};
pub(super) use parts::OpenAt;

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
    /// Behind the last bracket.
    end: Course,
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
    /// The first place that reads as it did, now that more `%%` are settled.
    holds_from: Cell<usize>,
    /// The reading that it goes on like, from its bracket with this number on, and where.
    rest: Option<(Rc<Self>, usize, usize)>,
    /// For parts that may end in notes.
    detail: Option<Box<BracketDetail>>,
}

impl BracketReading {
    pub(super) fn new(note_bracket: usize, delimiters_in_front: usize) -> Self {
        let mut reading = Self::without_note(delimiters_in_front);
        reading.write(note_bracket, Step::Opens, 0);
        reading
    }

    /// A reading of every bracket from `origin` on, in a pass in which every caret pair opens.
    pub(super) fn of_all(origin: Origin) -> Self {
        Self::without_note(0).with_detail(origin)
    }

    pub(super) fn with_detail(mut self, origin: Origin) -> Self {
        self.detail = Some(Box::new(BracketDetail::new(origin)));
        self
    }

    fn without_note(delimiters_in_front: usize) -> Self {
        Self {
            rows: Vec::new(),
            end: Course::default(),
            extensions: Vec::new(),
            delimiters_in_front,
            delimiters: 0,
            refused: 0,
            refused_extension: false,
            tail_in_doubt: false,
            last_tail: None,
            holds_from: Cell::new(0),
            rest: None,
            detail: None,
        }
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

    /// A closer at `at` closed nothing. It may close a bracket that a later read leaves open.
    pub(super) fn close_nothing(&mut self, at: usize) {
        self.write(at, Step::Closes, 0);
    }

    pub(super) const fn detail(&mut self) -> Option<&mut BracketDetail> {
        match &mut self.detail {
            Some(detail) => Some(detail),
            None => None,
        }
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

    /// The number of the bracket at `at`, where the reading still holds.
    fn holds(&self, at: usize) -> Option<usize> {
        if at < self.holds_from.get() { None } else { self.number(at) }
    }

    /// The number of the bracket at `at`.
    fn number(&self, at: usize) -> Option<usize> {
        self.rows.binary_search_by_key(&at, |row| row.at).ok()
    }

    /// The reading ends with the content `text`.
    fn end_with_content(&mut self, text: &str) {
        self.end(Course::default());
        if let Some(detail) = &mut self.detail {
            detail.finish(text, &self.rows, Joint { at: text.len(), rest: None });
        }
    }

    /// The reading ends: behind it the depth moves as `rest` tells.
    fn end(&mut self, rest: Course) {
        self.end = rest;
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

    /// Goes on like `rest` from its bracket at `at` in `text` on.
    fn join(&mut self, rest: &Rc<Self>, at: usize, text: &str) {
        self.delimiters = self.delimiters.max(rest.delimiters);
        self.refused += rest.refused;
        self.tail_in_doubt |= rest.tail_in_doubt || self.refused_extension && rest.last_tail >= Some(at);
        self.refused_extension |= rest.refused_extension;
        self.last_tail = self.last_tail.max(rest.last_tail);
        let number = rest.number(at);
        let row = number.and_then(|number| rest.rows.get(number));
        self.end(row.map_or(rest.end, |row| row.course));
        if let (Some(detail), Some(number)) = (&mut self.detail, number) {
            let rest_detail = rest.detail.as_deref().map(|detail| (detail, number));
            detail.finish(text, &self.rows, Joint { at, rest: rest_detail });
            self.rest = Some((Rc::clone(rest), number, at));
        }
    }

    /// Whether another reading with `open` brackets behind its note, none of an extension, goes on
    /// like this one from the bracket at `at` until its note closes. The closer of an extension
    /// takes no link tail, so none may close here either.
    fn goes_on_from(&self, at: usize, open: usize) -> bool {
        let row = self.holds(at).and_then(|number| self.rows.get(number));
        row.is_some_and(|row| row.above_extension.is_none_or(|above| above >= open))
    }

    /// See `NoteRecord::closes`; `None` too where the reading holds no such note.
    fn closes(&self, note_bracket: usize, room: usize, likely: bool) -> Option<bool> {
        if self.tail_in_doubt {
            return None;
        }
        let number = self.number(note_bracket)?;
        let behind = self.rows.get(number + 1).map_or(self.end, |row| row.course);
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
    whole: VecDeque<Rc<BracketReading>>,
    /// The last reading that met one of them.
    joined: Option<Rc<BracketReading>>,
    /// The last pass over the rest of the content in which every caret pair opened.
    opened: Option<BracketReading>,
    /// The readings of the notes in front of a walk in a note, and what is open in each there.
    in_front: Vec<(Rc<BracketReading>, InFront)>,
    /// The depth cap where the readings also tell what holds whatever becomes of each `%%`.
    detail_cap: Option<usize>,
}

/// The brackets that are open in the reading of a note when another one in it closes.
#[derive(Clone, Copy)]
struct InFront {
    depth: usize,
    /// Those above the note, and how many more entries may be open.
    above: usize,
    room: usize,
}

impl NoteRecord {
    pub(super) fn is_empty(&self) -> bool {
        self.whole.is_empty()
    }

    /// The note of `reading` stayed open to the end of the content.
    pub(super) fn finish(&mut self, mut reading: BracketReading, text: &str) {
        reading.end_with_content(text);
        if self.whole.len() == MOST_READINGS {
            self.whole.pop_front();
        }
        self.whole.push_back(Rc::new(reading));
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
    pub(super) fn learn(&mut self, ahead: Ahead, text: &str) -> Option<bool> {
        match ahead {
            Ahead::Closed => Some(true),
            Ahead::Open(reading) => {
                self.finish(reading, text);
                Some(false)
            }
            Ahead::Meets(mut reading, number, at) => {
                if let Some(rest) = self.whole.get(number) {
                    reading.join(rest, at, text);
                    self.joined = Some(Rc::new(reading));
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
        self.reading(start)?.closes(start + 1, room, likely)
    }

    /// The reading that holds the note at `start`.
    fn reading(&self, start: usize) -> Option<&Rc<BracketReading>> {
        self.joined.iter().chain(&self.whole).find(|reading| reading.holds(start + 1).is_some())
    }
}
