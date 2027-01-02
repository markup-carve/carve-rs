//! For tests: other ways to read a content.
use super::{Mark, OwnReads, Passes, Scanned, Tok};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::inline) enum Mode {
    Usual,
    /// Without the second reading.
    First,
    /// The second reading settles each content in which a `%%` is to be settled.
    Second,
    /// The rule word for word (C2-I-024, C2-I-074): each `%%` is text at first, the leftmost one that
    /// stands in no image becomes a comment, and the content is read again. That takes a whole read per
    /// comment.
    Literal,
}

thread_local! {
    static MODE: Cell<Mode> = const { Cell::new(Mode::Usual) };
    static CAP: Cell<usize> = const { Cell::new(crate::tables::INLINE_DEPTH) };
    static READ: Cell<usize> = const { Cell::new(0) };
    static SETTLED: Cell<usize> = const { Cell::new(0) };
}

pub(in crate::inline) fn mode() -> Mode {
    MODE.get()
}

pub(in crate::inline) fn with_mode<T>(mode: Mode, read: impl FnOnce() -> T) -> T {
    let before = MODE.replace(mode);
    let told = read();
    MODE.set(before);
    told
}

/// The depth cap, which a test may lower so that short inputs reach it.
pub(in crate::inline) fn cap() -> usize {
    CAP.get()
}

pub(in crate::inline) fn with_cap<T>(cap: usize, read: impl FnOnce() -> T) -> T {
    let before = CAP.replace(cap);
    let told = read();
    CAP.set(before);
    told
}

/// The second reading took passes over so many bytes.
pub(in crate::inline) fn count_read(bytes: usize) {
    READ.set(READ.get() + bytes);
}

/// The bytes that second readings read since this was last asked.
pub(in crate::inline) fn take_read() -> usize {
    READ.take()
}

/// A second reading came to its end without a guess.
pub(in crate::inline) fn count_settled() {
    SETTLED.set(SETTLED.get() + 1);
}

/// How many did since this was last asked.
pub(in crate::inline) fn take_settled() -> usize {
    SETTLED.take()
}

impl<'a> Passes<'_, '_, 'a> {
    pub(super) fn read_literally(mut self, mut toks: Vec<Tok<'a>>) -> Scanned<'a> {
        let start = Mark::default();
        loop {
            self.own = OwnReads::new(self.c.text.len());
            let read = self.settle_notes(toks, &start);
            let Some(at) = self.images.first_kept_outside(read.alts.images()) else {
                return self.finish(read.out);
            };
            self.images.settle(at);
            toks = read.out.toks;
        }
    }
}
