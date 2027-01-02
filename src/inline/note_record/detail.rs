//! C2-I-089 with C2-I-118: what the brackets of one reading tell whatever becomes of each `%%` among
//! them. Parts of a content that may end in a note ask whether that note stays open behind them.
use super::{Row, Step};
use std::cell::OnceCell;

/// Stands for more brackets than may be open. Sums of it are capped here.
const ANY: usize = 1 << 29;

/// How far the depth falls below a place, and from its highest point behind it.
#[derive(Clone, Copy, Default)]
struct Fall {
    below: usize,
    fall: usize,
}

impl Fall {
    /// Goes back over a place that opens or closes so many brackets.
    fn back(&mut self, opens: usize, closes: usize) {
        self.fall = self.fall.max(self.below);
        self.below = (self.below + closes).saturating_sub(opens).min(ANY);
    }

    fn raise(&mut self, other: Self) {
        self.below = self.below.max(other.below);
        self.fall = self.fall.max(other.fall);
    }
}

/// How far the depth falls at most, whatever becomes of each `%%`: a comment takes the rest of its
/// line, and an atom that starts in it then reads as text up to the next line that starts outside
/// every atom.
#[derive(Clone, Copy, Default)]
struct WorstFall {
    read: Fall,
    /// Where no atom hides a bracket, and the same at the next line start.
    text: Fall,
    line: Fall,
}

/// What stands at one place besides its text.
#[derive(Clone, Copy, Default)]
struct Place {
    step: Option<Step>,
    starts_line: bool,
    is_percent: bool,
}

impl WorstFall {
    /// Goes back over the byte at `at`.
    fn back(&mut self, text: &[u8], at: usize, place: Place) {
        let (opens, closes) = place.step.map_or((0, 0), |step| match step {
            Step::Opens => (1, 0),
            Step::Closes => (0, 1),
        });
        self.read.back(opens, closes);
        let (opens, closes) = text_step(text, at);
        self.text.back(opens, closes);
        if place.is_percent {
            self.read.raise(self.line);
            self.text.raise(self.line);
        }
        if place.starts_line {
            self.text = self.read;
        }
        if at > 0 && text.get(at - 1) == Some(&b'\n') {
            self.line = self.text;
        }
    }
}

/// The brackets that the byte at `at` opens and closes where no atom hides it. A code span may hide
/// any number of them.
fn text_step(text: &[u8], at: usize) -> (usize, usize) {
    match text.get(at) {
        Some(b'`') => (0, ANY),
        Some(b']') if changes_tail(text, at) => (0, ANY),
        Some(b']') => (0, 1),
        Some(b'[') if at == 0 || text.get(at - 1) != Some(&b'\\') => (1, 0),
        _ => (0, 0),
    }
}

/// Whether the text behind the closer at `at` holds other brackets where the closer takes it as its
/// tail. That of a note or of an extension takes none, and neither does one that closes nothing.
fn changes_tail(text: &[u8], at: usize) -> bool {
    let (close, marks): (u8, &[u8]) = match text.get(at + 1) {
        Some(b'[') => (b']', b"_ ^-"),
        Some(b'(') => (b')', b"_ ^-"),
        Some(b'{') => (b'}', b"_ .#-"),
        _ => return false,
    };
    let tail = text.get(at + 2..).unwrap_or_default();
    let end = tail.iter().find(|byte| !byte.is_ascii_alphanumeric() && !marks.contains(byte));
    end != Some(&close)
}

/// What is known of one bracket besides its row.
#[derive(Clone, Copy, Default)]
struct RowDetail {
    /// How many brackets are open behind it.
    depth: usize,
    /// From the bracket on, and from the place behind it on.
    at: WorstFall,
    behind: Fall,
}

/// A line of the content that starts outside every atom.
struct LineRow {
    at: usize,
    depth: usize,
    room: usize,
    worst: Fall,
}

/// Where a reading starts, with how many brackets open and room for how many more entries.
#[derive(Clone, Copy)]
pub(in crate::inline) struct Origin {
    pub(in crate::inline) at: usize,
    pub(in crate::inline) depth: usize,
    pub(in crate::inline) room: usize,
}

impl Origin {
    fn after(self, depth: usize, row: &Row) -> usize {
        match row.step {
            Step::Opens => (depth + 1).min(self.depth + self.room),
            Step::Closes => depth.saturating_sub(1),
        }
    }
}

pub(in crate::inline) struct BracketDetail {
    pub(super) origin: Origin,
    lines: Vec<LineRow>,
    /// The `%%` that were read as text, which may yet be comments.
    percents: Vec<usize>,
    /// The last closer of a bracket in front of its line whose tail depends on what it closes.
    tail_to: Option<usize>,
    /// The most entries that were open where an opener was read.
    pub(super) peak: usize,
    rows: Vec<RowDetail>,
    /// The depth behind each row of the reading that goes on behind this one.
    rest_depths: OnceCell<Vec<usize>>,
}

/// Where a reading ends: at `at`, in front of the bracket of `rest` with this number.
#[derive(Clone, Copy)]
pub(super) struct Joint<'r> {
    pub(super) at: usize,
    pub(super) rest: Option<(&'r BracketDetail, usize)>,
}

impl BracketDetail {
    pub(super) fn new(origin: Origin) -> Self {
        Self {
            origin,
            lines: Vec::new(),
            percents: Vec::new(),
            tail_to: None,
            peak: 0,
            rows: Vec::new(),
            rest_depths: OnceCell::new(),
        }
    }

    pub(in crate::inline) fn start_line(&mut self, at: usize, depth: usize, room: usize) {
        self.lines.push(LineRow { at, depth, room, worst: Fall::default() });
    }

    pub(in crate::inline) fn keep_percent(&mut self, at: usize) {
        self.percents.push(at);
    }

    /// The closer at `at` closed the bracket that opened at `open`, or none.
    pub(in crate::inline) fn close(&mut self, text: &str, at: usize, open: Option<usize>) {
        let line = self.lines.last().map_or(self.origin.at, |line| line.at);
        if open.is_none_or(|open| open < line) && changes_tail(text.as_bytes(), at) {
            self.tail_to = Some(at);
        }
    }

    /// Whether each closer behind `at` takes the same tail where it closes another bracket in front of
    /// its line.
    pub(super) fn keeps_tails(&self, at: usize) -> bool {
        self.tail_to.is_none_or(|tail| at > tail)
    }

    /// The reading of `rows` ends.
    pub(super) fn finish(&mut self, text: &str, rows: &[Row], end: Joint<'_>) {
        self.percents.sort_unstable();
        self.percents.dedup();
        let mut depth = self.origin.depth;
        self.rows.clear();
        for row in rows {
            if row.at >= self.origin.at {
                depth = self.origin.after(depth, row);
            }
            self.rows.push(RowDetail { depth, ..RowDetail::default() });
        }
        let worst = end.rest.and_then(|(rest, number)| rest.rows.get(number)).map(|row| row.at);
        self.finish_worst(text.as_bytes(), rows, end.at, worst.unwrap_or_default());
    }

    fn finish_worst(&mut self, text: &[u8], rows: &[Row], end: usize, mut worst: WorstFall) {
        let from = rows.first().map_or(end, |row| row.at).min(self.origin.at);
        let mut rows = rows.iter().zip(&mut self.rows).rev().peekable();
        let mut lines = self.lines.iter_mut().rev().peekable();
        let mut percents = self.percents.iter().rev().peekable();
        for at in (from..end).rev() {
            let row = rows.next_if(|(row, _)| row.at == at);
            let line = lines.next_if(|line| line.at == at);
            let place = Place {
                step: row.as_ref().map(|(row, _)| row.step),
                starts_line: line.is_some(),
                is_percent: percents.next_if(|percent| **percent == at).is_some(),
            };
            let behind = worst.read;
            worst.back(text, at, place);
            if let Some((_, detail)) = row {
                detail.behind = behind;
                detail.at = worst;
            }
            if let Some(line) = line {
                line.worst = worst.read;
            }
        }
    }

    fn line(&self, at: usize) -> Option<&LineRow> {
        let number = self.lines.binary_search_by_key(&at, |line| line.at).ok()?;
        self.lines.get(number)
    }

    pub(super) fn starts_line(&self, at: usize) -> bool {
        self.line(at).is_some()
    }

    /// Whether each bracket that is open at the line start `at`, but the last `above` of them, stays
    /// open with less than `room` entries behind it, whatever becomes of each `%%` there.
    pub(super) fn line_stays_open(&self, at: usize, room: usize, above: usize) -> bool {
        self.line(at).is_some_and(|line| line.worst.below <= above && line.worst.fall < room)
    }

    /// The same behind the bracket with this number, itself included.
    pub(super) fn bracket_stays_open(&self, number: usize, room: usize) -> bool {
        self.rows.get(number).is_some_and(|row| row.behind.below == 0 && row.behind.fall < room)
    }

    /// Whether the text from the line start `at` on finds room as it did where now `depth` brackets are
    /// open there and `room` is left: it stands alike, or each opener finds room in both.
    pub(super) fn had_room(&self, at: usize, depth: usize, room: usize, cap: usize) -> bool {
        self.line(at).is_some_and(|line| {
            (line.depth == depth && line.room == room) || (self.peak < cap && self.peak + line.room < room + cap)
        })
    }

    /// How many brackets were open behind the first `count` ones of the reading, where an opener
    /// without room is text (C2-I-118).
    pub(super) fn depth_behind(&self, count: usize) -> usize {
        let last = count.checked_sub(1).and_then(|number| self.rows.get(number));
        last.map_or(self.origin.depth, |row| row.depth)
    }

    /// The same behind the first `count` ones of `rest`, which goes on behind the reading from its
    /// bracket with the number `from` on.
    pub(super) fn depth_in_rest(&self, rest: &[Row], from: usize, count: usize) -> usize {
        let depths = self.rest_depths.get_or_init(|| {
            let start = self.depth_behind(self.rows.len());
            let rows = rest.get(from..).unwrap_or_default();
            let depths = rows.iter().scan(start, |depth, row| {
                *depth = self.origin.after(*depth, row);
                Some(*depth)
            });
            depths.collect()
        });
        let last = count.checked_sub(from + 1).and_then(|number| depths.get(number));
        last.copied().unwrap_or_else(|| self.depth_behind(self.rows.len()))
    }
}
