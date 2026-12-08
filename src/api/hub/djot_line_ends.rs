//! carve#7761, carve-js#6190: a CRLF is one Djot line ending, so the Djot
//! input is read with each CRLF as LF and every reported offset maps back.

use std::borrow::Cow;

/// The offset in the read text of each LF that ended a CRLF, ascending.
#[derive(Debug, Default)]
pub(crate) struct LineEnds {
    lfs: Vec<usize>,
}

impl LineEnds {
    /// `input` with each CRLF read as LF, and the map back to `input`.
    pub(crate) fn read(input: &str) -> (Cow<'_, str>, Self) {
        if !input.contains("\r\n") {
            return (Cow::Borrowed(input), Self::default());
        }
        let mut lfs = Vec::new();
        for (at, _) in input.match_indices("\r\n") {
            lfs.push(at - lfs.len());
        }
        (Cow::Owned(input.replace("\r\n", "\n")), Self { lfs })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lfs.is_empty()
    }

    /// The input offset of `at`; an offset at an LF that ended a CRLF moves to its CR.
    pub(crate) fn offset(&self, at: usize) -> usize {
        at + self.lfs.partition_point(|&lf| lf < at)
    }

    pub(crate) fn map(&self, entries: &mut [super::super::Entry]) {
        if self.is_empty() {
            return;
        }
        for entry in entries {
            if let Some(range) = entry.range.as_mut() {
                range.start_offset = self.offset(range.start_offset);
                range.end_offset = self.offset(range.end_offset);
            }
        }
    }
}
