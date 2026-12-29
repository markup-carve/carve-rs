//! The parse of a written source that the steps behind a write with a loss share.

use crate::Arena;
use crate::view::V;
use std::cell::OnceCell;

/// The parse of the first source that is read. A source that takes no backslash is read by more than one step.
pub(crate) struct ReadBack<'a> {
    /// Filled with the first source, because most writes read none.
    arena: &'a OnceCell<Arena>,
    first: OnceCell<(&'a str, V<'a>)>,
}

impl<'a> ReadBack<'a> {
    pub(crate) const fn new(arena: &'a OnceCell<Arena>) -> Self {
        Self {
            arena,
            first: OnceCell::new(),
        }
    }

    /// Whether [`Self::of`] has a parse of `source` already.
    pub(super) fn holds(&self, source: &str) -> bool {
        self.first.get().is_some_and(|(held, _)| *held == source)
    }

    /// The parse of `source`, or `None` where it does not parse or the first source was another one.
    pub(super) fn of(&self, source: &str) -> Option<V<'a>> {
        if self.first.get().is_none() {
            let arena = self.arena.get_or_init(|| Arena::for_input(source));
            let source = arena.str(source);
            let read = parse(source, arena)?;
            // It is empty, so this keeps the parse.
            let _ = self.first.set((source, read));
        }
        let (held, read) = self.first.get()?;
        (*held == source).then_some(*read)
    }
}

/// The parse of `source` with the default options.
pub(super) fn parse<'a>(source: &'a str, arena: &'a Arena) -> Option<V<'a>> {
    let options = crate::RenderOptions::default();
    let (doc, _, _) = crate::prepare(source, &options, arena, &mut Vec::new()).ok()?;
    Some(V::Doc(arena.alloc(doc)))
}
