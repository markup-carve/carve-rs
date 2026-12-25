//! C2-I-074: what one read to the end of a content tells of the parts behind it. While an image is
//! open every `%%` that is not settled is text, so what stands behind a line start pairs alike
//! whatever is open in front. A part may therefore end there without another read to the end, once
//! the record shows that nothing behind it reaches an open image.

/// How the depth moves over the brackets from one place on, none refused for want of room.
#[derive(Clone, Copy, Default)]
struct Course {
    /// How far it falls below where it starts.
    below: usize,
    /// How far it falls from its highest point, and how far it rises.
    fall: usize,
    rise: usize,
    /// The first closer that takes a bracket in front.
    taker: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Opens,
    Closes,
}

struct Row {
    step: Step,
    /// Whether an image may form with this closer.
    forms: bool,
    course: Course,
    /// The closer that takes the next bracket in front.
    next: Option<usize>,
    /// How many closers that take one, from this one on, no image forms with.
    formless: usize,
}

/// What stands around a closing bracket.
pub(super) struct Closer {
    /// Whether an image may form with it.
    pub(super) forms: bool,
    /// Whether it closes a bracket that takes a link tail or a label.
    pub(super) takes_tail: bool,
    /// Whether something that reads like one follows.
    pub(super) has_tail: bool,
}

/// A read so far.
#[derive(Default)]
pub(super) struct RestReading {
    rows: Vec<Row>,
    /// The line starts it read, with the number of the first bracket behind each.
    lines: Vec<(usize, usize)>,
    /// The most delimiters that were open at once, and those that found no room.
    delimiters: usize,
    refused: usize,
    /// In front of this offset the content reads in another way where an image is open.
    varies_to: usize,
    /// In front of this offset it does where the brackets in front are others.
    takes_tail_to: usize,
}

impl RestReading {
    pub(super) fn open(&mut self) {
        self.push(Step::Opens, false);
    }

    pub(super) fn close(&mut self, at: usize, closer: &Closer) {
        self.push(Step::Closes, closer.forms);
        if closer.has_tail && !closer.takes_tail {
            self.takes_tail_to = at + 1;
        }
    }

    fn push(&mut self, step: Step, forms: bool) {
        self.rows.push(Row {
            step,
            forms,
            course: Course::default(),
            next: None,
            formless: 0,
        });
    }

    pub(super) fn line(&mut self, at: usize) {
        self.lines.push((at, self.rows.len()));
    }

    pub(super) fn delimiter(&mut self, open: usize, has_room: bool) {
        self.delimiters = self.delimiters.max(open);
        self.refused += usize::from(!has_room);
    }

    /// What stands at `at` may read in another way in a later part.
    pub(super) fn vary(&mut self, at: usize) {
        self.varies_to = self.varies_to.max(at + 1);
    }

    /// The read came to the end of the content.
    pub(super) fn finish(mut self, caret_in_note: bool) -> RestRecord {
        let mut behind = Course::default();
        for number in (0..self.rows.len()).rev() {
            let next = behind.taker;
            let (taken, formless) = next
                .and_then(|taker| self.rows.get(taker))
                .map_or((None, usize::MAX), |row| (row.next, row.formless));
            let Some(row) = self.rows.get_mut(number) else {
                continue;
            };
            let course = match row.step {
                Step::Opens => Course {
                    below: behind.below.saturating_sub(1),
                    fall: behind.fall,
                    rise: behind.rise + 1,
                    // The first closer takes the bracket that opens here.
                    taker: taken,
                },
                Step::Closes => {
                    row.next = next;
                    row.formless = if row.forms { 0 } else { formless.saturating_add(1) };
                    Course {
                        below: behind.below + 1,
                        fall: behind.fall.max(behind.below + 1),
                        rise: behind.rise.saturating_sub(1),
                        taker: Some(number),
                    }
                }
            };
            row.course = course;
            behind = course;
        }
        RestRecord {
            read: self,
            caret_in_note,
        }
    }
}

/// The entries that are open where a part may end.
pub(super) struct Front {
    /// The brackets above the outermost open image, itself included.
    pub(super) to_image: usize,
    /// How many more entries may be open.
    pub(super) room: usize,
}

/// How a part ends at a line start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rest {
    /// No bracket behind it closes one in front. So many entries may open there at once.
    Apart(usize),
    /// Some do, but no image in front forms with them.
    TakesBrackets(usize),
}

/// The last read in which every caret pair opened that came to the end.
pub(super) struct RestRecord {
    read: RestReading,
    /// Whether it met a caret pair in a note, so that the notes may yet change which images form.
    caret_in_note: bool,
}

impl RestRecord {
    /// The content reads as it did from `at` on.
    pub(super) fn hold_from(&mut self, at: usize) {
        self.read.varies_to = self.read.varies_to.max(at);
    }

    /// Whether each bracket that is open at the line start `at` stays open where every caret pair
    /// opens, with `room` for more entries.
    pub(super) fn stays_open(&self, at: usize, room: usize) -> bool {
        self.course(at).is_some_and(|course| {
            course.below == 0 && course.fall + self.read.delimiters + self.read.refused <= room
        })
    }

    fn course(&self, at: usize) -> Option<Course> {
        if at < self.read.varies_to {
            return None;
        }
        let line = self.read.lines.binary_search_by_key(&at, |line| line.0).ok()?;
        let (_, number) = self.read.lines.get(line)?;
        Some(self.read.rows.get(*number).map_or_else(Course::default, |row| row.course))
    }

    /// How the content reads behind the line start at `at`, or `None` where only reading it tells.
    pub(super) fn behind(&self, at: usize, front: &Front) -> Option<Rest> {
        if self.caret_in_note || at < self.read.takes_tail_to {
            return None;
        }
        let course = self.course(at)?;
        let read = &self.read;
        let marks = read.delimiters + read.refused;
        let most = course.rise + marks;
        // Past the room an opener is text and its closer takes one in front of it.
        if course.below == 0 && course.fall + marks <= front.room {
            return Some(Rest::Apart(most));
        }
        // Behind the closer of the outermost image nothing matters: no `%%` in front is in one.
        let formless = course
            .taker
            .and_then(|taker| read.rows.get(taker))
            .map_or(usize::MAX, |row| row.formless);
        (most <= front.room && formless >= front.to_image).then_some(Rest::TakesBrackets(most))
    }
}
