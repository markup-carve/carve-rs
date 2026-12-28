//! What the written line in front of an inline node holds, up to the first content of a body. The line ending takes a CR at
//! the end of a line (C2-W-016), so a line of one CR is blank unless content follows on it.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    /// Nothing, in a slot where a CR counts as content.
    Strict,
    /// Nothing, behind an attribute line that keeps a footnote: a CR in front of a line feed counts as content too.
    Attributed,
    /// Nothing.
    Blank,
    /// One CR, which the line ending takes if it stays the last.
    Cr,
    Content,
}

impl Line {
    /// The line behind a line break.
    pub(super) fn broken(self) -> Self {
        match self {
            Self::Strict | Self::Attributed => self,
            _ => Self::Blank,
        }
    }

    /// The line behind `text`, with the end of the last line break in front of its first content, or 0.
    pub(super) fn read(mut self, text: &str) -> (Self, usize) {
        let bytes = text.as_bytes();
        let mut opened = 0;
        for (at, byte) in bytes.iter().enumerate() {
            match byte {
                b' ' | b'\t' => {}
                b'\n' => {
                    self = self.broken();
                    opened = at + 1;
                }
                b'\r' if self == Self::Blank => self = Self::Cr,
                // C2-B-010: a CR directly before a line feed is part of the line end.
                b'\r' if self == Self::Strict && bytes.get(at + 1) == Some(&b'\n') => {}
                _ => return (Self::Content, opened),
            }
        }
        (self, opened)
    }
}
