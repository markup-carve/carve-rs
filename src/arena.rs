//! The arena a tree lives in: nodes, child lists and strings in one bump
//! allocator, freed together when the arena is dropped.

use crate::ast::{Attrs, Node, owned};
use bumpalo::Bump;
use serde_json::Value;
use std::cell::{Cell, RefCell};

/// A bump whose chunk is larger than this is freed, not kept for the next arena.
const KEEP: usize = 1 << 24;

thread_local! {
    /// The reset bump of the last arena of the thread. Chunks of 128 KiB and
    /// more come from fresh pages of the system on every allocation, so a
    /// bump made anew for each document pays a page fault per 4 KiB.
    static SPARE: RefCell<Option<Bump>> = const { RefCell::new(None) };
}

fn spare() -> Option<Bump> {
    SPARE
        .try_with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()))
        .ok()
        .flatten()
}

/// Holds the memory of one or more trees. A tree borrows its arena (and the
/// source it was parsed from) for `'a`. Dropping it frees every tree in it;
/// its largest chunk is kept for the next arena of the thread.
pub struct Arena {
    bump: Bump,
    /// JSON values own heap memory and the bump runs no destructors: they
    /// live here, where dropping the arena drops them.
    values: typed_arena::Arena<Value>,
    /// The parser built a snippet use here; expansion reads this, not the tree (C2-N-091).
    snippet_use: Cell<bool>,
    /// The files of positions copied in from an owned tree (C2-A-142); a
    /// [`FileRef`](crate::ast::FileRef) indexes it.
    files: RefCell<Files>,
}

#[derive(Default)]
struct Files {
    list: Vec<owned::Str>,
    index: std::collections::HashMap<owned::Str, usize>,
}

impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Arena {
    fn drop(&mut self) {
        let mut bump = std::mem::take(&mut self.bump);
        bump.reset();
        if bump.allocated_bytes() <= KEEP {
            let _ = SPARE.try_with(|s| {
                if let Ok(mut s) = s.try_borrow_mut() {
                    *s = Some(bump);
                }
            });
        }
    }
}

impl Arena {
    pub(crate) fn allocated_bytes(&self) -> usize {
        self.bump.allocated_bytes()
    }

    /// An empty arena.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bump: spare().unwrap_or_default(),
            values: typed_arena::Arena::new(),
            snippet_use: Cell::new(false),
            files: RefCell::default(),
        }
    }

    /// An arena whose first chunk holds at least `bytes`.
    #[must_use]
    pub fn with_capacity(bytes: usize) -> Self {
        let bump = spare()
            .filter(|b| b.chunk_capacity() >= bytes)
            .unwrap_or_else(|| Bump::with_capacity(bytes));
        Self {
            bump,
            values: typed_arena::Arena::new(),
            snippet_use: Cell::new(false),
            files: RefCell::default(),
        }
    }

    /// An arena whose first chunk fits the tree of a typical document as long as `input`.
    #[must_use]
    pub fn for_input(input: &str) -> Self {
        Self::with_capacity(input.len().saturating_mul(4).clamp(1 << 12, 1 << 26))
    }

    pub(crate) fn note_snippet_use(&self) {
        self.snippet_use.set(true);
    }

    /// Whether the parser built a snippet use in this arena.
    pub(crate) fn has_snippet_use(&self) -> bool {
        self.snippet_use.get()
    }

    /// Moves a node into the arena. The bump runs no destructors, so a type
    /// that owns heap memory does not compile here; JSON goes to [`Arena::json`].
    pub(crate) fn alloc<T>(&self, v: T) -> &mut T {
        const { assert!(!std::mem::needs_drop::<T>(), "the bump would leak it") };
        self.bump.alloc(v)
    }

    /// A copy of `s` in the arena.
    pub(crate) fn str(&self, s: &str) -> &str {
        if s.is_empty() {
            ""
        } else {
            self.bump.alloc_str(s)
        }
    }

    pub(crate) fn strs(&self, v: &[String]) -> &[&str] {
        if v.is_empty() {
            return &[];
        }
        self.bump
            .alloc_slice_fill_iter(v.iter().map(|s| self.str(s)))
    }

    /// Owned positions in the arena.
    pub(crate) fn positions(&self, v: &[owned::Pos]) -> &[crate::ast::Pos] {
        if v.is_empty() {
            return &[];
        }
        self.bump
            .alloc_slice_fill_iter(v.iter().map(|p| p.in_arena(self)))
    }

    /// The reference of `file` in this arena.
    pub(crate) fn file(&self, file: &owned::Str) -> crate::ast::FileRef {
        let mut files = self.files.borrow_mut();
        let Files { list, index } = &mut *files;
        let at = *index.entry(file.clone()).or_insert_with(|| {
            list.push(file.clone());
            list.len() - 1
        });
        crate::ast::FileRef::at(at)
    }

    /// The file `r` refers to, when it was made by this arena.
    pub(crate) fn file_of(&self, r: crate::ast::FileRef) -> Option<owned::Str> {
        self.files.borrow().list.get(r.index()).cloned()
    }

    pub(crate) fn value(&self, v: &Value) -> &Value {
        self.values.alloc(v.clone())
    }

    /// A copy of the JSON object `m` in the arena.
    pub(crate) fn map(
        &self,
        m: &serde_json::Map<String, Value>,
    ) -> &serde_json::Map<String, Value> {
        static EMPTY: std::sync::LazyLock<serde_json::Map<String, Value>> =
            std::sync::LazyLock::new(serde_json::Map::new);
        match self.values.alloc(Value::Object(m.clone())) {
            Value::Object(m) => m,
            _ => &EMPTY,
        }
    }

    /// The items of `it` in the arena.
    pub(crate) fn slice<T, I: ExactSizeIterator<Item = T>>(&self, it: I) -> &mut [T] {
        const { assert!(!std::mem::needs_drop::<T>(), "the bump would leak it") };
        self.bump.alloc_slice_fill_iter(it)
    }

    pub(crate) fn json(&self, v: Value) -> &Value {
        self.values.alloc(v)
    }

    pub(crate) fn attrs(&self, a: &owned::Attrs) -> &Attrs<'_> {
        self.bump.alloc(a.in_arena(self))
    }

    /// The nodes of `v` moved into the arena; `v` is left empty for reuse.
    pub(crate) fn nodes<'a>(&'a self, v: &mut Vec<Node<'a>>) -> &'a mut [Node<'a>] {
        if v.is_empty() {
            return &mut [];
        }
        self.bump.alloc_slice_fill_iter(v.drain(..))
    }

    /// The nodes of an iterator of known length as a child list.
    pub(crate) fn fill<'a, I>(&'a self, it: I) -> &'a mut [Node<'a>]
    where
        I: ExactSizeIterator<Item = Node<'a>>,
    {
        if it.len() == 0 {
            return &mut [];
        }
        self.bump.alloc_slice_fill_iter(it)
    }

    /// One node as a child list.
    pub(crate) fn one<'a>(&'a self, n: Node<'a>) -> &'a mut [Node<'a>] {
        std::slice::from_mut(self.bump.alloc(n))
    }

    pub(crate) fn nodes_from<'a>(&'a self, v: &[owned::Node]) -> &'a mut [Node<'a>] {
        if v.is_empty() || crate::ast::deep::left_out(v.as_ptr().addr()) {
            return &mut [];
        }
        self.copies(v)
    }

    pub(crate) fn copies<'a>(&'a self, v: &[owned::Node]) -> &'a mut [Node<'a>] {
        self.bump
            .alloc_slice_fill_iter(v.iter().map(|n| n.in_arena(self)))
    }

    pub(crate) fn pairs(&self, v: &[(String, String)]) -> &[(&str, &str)] {
        if v.is_empty() {
            return &[];
        }
        self.bump
            .alloc_slice_fill_iter(v.iter().map(|(k, x)| (self.str(k), self.str(x))))
    }
}

#[cfg(test)]
mod tests {
    /// C2-A-035: one fold per run gives what a fold per block gives, on each kind of host.
    #[test]
    fn a_run_of_attribute_blocks_keeps_the_last_value_at_the_first_place() {
        let run = "{b=1 #x .c}{a=2}{B=3 .d}{a=4 #y}";
        let attrs = "id=\"y\" class=\"c d\" b=\"3\" a=\"4\"";
        let html = |s: &str| crate::render(s, &crate::RenderOptions::default());
        assert_eq!(
            html(&format!("*x*{run}")),
            format!("<p><strong {attrs}>x</strong></p>")
        );
        assert_eq!(
            html(&format!("`x`{run}")),
            format!("<p><code {attrs}>x</code></p>")
        );
        assert_eq!(
            html(&format!("[x]{run}")),
            format!("<p><span {attrs}>x</span></p>")
        );
        let lines = run.replace("}{", "}\n{");
        assert_eq!(html(&format!("{lines}\nx")), format!("<p {attrs}>x</p>"));
        assert_eq!(
            html("[x]{Abbr=1}{abbr=2}{Abbr=3}"),
            html("[x]{Abbr=1 abbr=2 Abbr=3}")
        );
    }

    /// The arena frees nothing: a value copied into it once per part of a run keeps every length.
    #[test]
    fn a_run_of_parts_takes_linear_memory() {
        for (name, input) in [
            (
                "continuation rows",
                format!("| a |\n{}", "+ continuation |\n".repeat(3000)),
            ),
            ("blocks on a leaf", format!("`x`{}", "{.a}".repeat(6000))),
            ("blocks on a pair", format!("*x*{}", "{.a}".repeat(6000))),
        ] {
            let arena = crate::Arena::for_input(&input);
            assert!(crate::parse_in(&input, &arena).is_ok());
            let used = arena.allocated_bytes();
            assert!(used < 64 * input.len(), "{name}: {used} bytes");
        }
    }
}
