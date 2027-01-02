//! What the scans of one content found out about its text alone. The passes and the parts share it,
//! so none of them searches the rest of the content again.
use super::atoms::{self, Label};
use crate::attr::BlockMemo;
use std::ops::Range;

/// Finds the closer of a braced atom. What a failed search passed is not searched again, so the
/// searches stay linear.
pub(super) struct CloserSearch {
    closer: &'static str,
    /// The last closer of the text, searched when the first opener asks.
    last: Option<Option<usize>>,
    without: Range<usize>,
}

impl CloserSearch {
    const fn new(closer: &'static str) -> Self {
        Self {
            closer,
            last: None,
            without: 0..0,
        }
    }

    pub(super) fn find(&mut self, text: &str, range: Range<usize>) -> Option<usize> {
        let last = *self.last.get_or_insert_with(|| text.rfind(self.closer));
        if last? < range.start
            || self.without.contains(&range.start) && range.end <= self.without.end
        {
            return None;
        }
        let at = range.start;
        let found = text.get(range.clone())?.find(self.closer);
        if found.is_none() {
            self.without = range;
        }
        found.map(|k| k + at)
    }
}

pub(super) struct TextMemo {
    /// A comment-only line ends an atom opened above it (C2-B-138).
    barriers: Vec<usize>,
    pub(super) percent_closers: CloserSearch,
    pub(super) hash_closers: CloserSearch,
    /// No unescaped `]` follows this offset.
    no_label_from: Option<usize>,
    /// The last label a `%%` cut: from its start to the `%%` no `]` ends one.
    cut_label: Range<usize>,
    /// The last searched id of a cross-reference, up to the byte that ends it.
    xref_id: Range<usize>,
    /// What the last failed search for a link destination left open.
    pub(super) unclosed_parens: Vec<usize>,
    pub(super) attr_blocks: BlockMemo,
}

impl Default for TextMemo {
    fn default() -> Self {
        Self {
            barriers: Vec::new(),
            percent_closers: CloserSearch::new("%}"),
            hash_closers: CloserSearch::new("#}"),
            no_label_from: None,
            cut_label: 0..0,
            xref_id: 0..0,
            unclosed_parens: Vec::new(),
            attr_blocks: BlockMemo::default(),
        }
    }
}

impl TextMemo {
    /// Forgets the last content and takes over `text`.
    pub(super) fn start(&mut self, text: &str) {
        let mut barriers = std::mem::take(&mut self.barriers);
        barriers.clear();
        if text.contains("%%") {
            comment_only_starts(text, &mut barriers);
        }
        *self = Self {
            barriers,
            ..Self::default()
        };
    }

    pub(super) fn capacity(&self) -> usize {
        self.barriers.capacity().max(self.unclosed_parens.capacity())
    }

    /// Where an atom that starts at `at` has to end.
    pub(super) fn atom_limit(&self, text: &str, at: usize) -> usize {
        let i = self.barriers.partition_point(|&start| start <= at);
        self.barriers.get(i).copied().unwrap_or(text.len())
    }

    /// Whether the text at `at` is no `</#`, or one whose id ends at a `>` (C2-I-096).
    pub(super) fn closes_xref(&mut self, text: &str, at: usize) -> bool {
        let Some(id) = text.get(at..).and_then(|rest| rest.strip_prefix("</#")) else {
            return true;
        };
        let start = at + "</#".len();
        if !self.xref_id.contains(&start) {
            let len = id.find(['>', ' ', '\n']).unwrap_or(id.len());
            self.xref_id = start..start + len;
        }
        text.as_bytes().get(self.xref_id.end) == Some(&b'>')
    }

    /// The label from `at`; once no `]` follows, none follows later either.
    pub(super) fn label(&mut self, text: &str, at: usize, comments: bool) -> Label {
        if self.no_label_from.is_some_and(|n| n <= at) {
            return Label::End;
        }
        if comments && self.cut_label.contains(&at) {
            return Label::Unclosed(self.cut_label.end);
        }
        let label = atoms::label(text, at, comments);
        match label {
            Label::Unclosed(comment) => self.cut_label = at..comment,
            Label::End => self.no_label_from = Some(at),
            Label::Ok(..) => {}
        }
        label
    }
}

pub(super) fn comment_only_starts(text: &str, starts: &mut Vec<usize>) {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if crate::syntax::comment_only(line.trim_start_matches([' ', '\t'])) {
            starts.push(at);
        }
        at += line.len();
    }
}
