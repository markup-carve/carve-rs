//! C2-I-104: the direction of a straight quote from its two neighbors, for the parser and for
//! `smartTypographyTree`.

use crate::chars::is_flank_space;
use crate::tables::{
    QUOTE_CHARS_CLOSE_AFTER, QUOTE_CLOSES_BEFORE_CHARS, QUOTE_OPENS_AFTER_CHARS,
    QUOTE_READS_NEXT_CHARS,
};

/// What stands directly behind a quote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Next {
    /// The end of the content, or a closing mark or bracket.
    #[default]
    End,
    /// An opening mark, an opening bracket or an atom.
    Node,
    /// A character of the same text; a space for a break or a no-break space.
    Char(char),
}

impl Next {
    /// The character a word or digit test reads.
    pub const fn char(self) -> Option<char> {
        match self {
            Self::Char(c) => Some(c),
            Self::End | Self::Node => None,
        }
    }

    /// Whether this closes a quote behind `previous`, a colon or an equals sign.
    fn closes(self, previous: char) -> bool {
        match self {
            Self::End => true,
            Self::Node => false,
            // A value behind `=` may start with punctuation.
            Self::Char(c) => {
                is_flank_space(c)
                    || QUOTE_CHARS_CLOSE_AFTER.contains(previous)
                        && QUOTE_CLOSES_BEFORE_CHARS.contains(c)
            }
        }
    }
}

/// Whether the quote behind the character `previous` needs its next neighbor.
pub fn reads_next(previous: char) -> bool {
    QUOTE_READS_NEXT_CHARS.contains(previous)
}

/// Whether a quote behind the character `previous` opens.
pub fn opens_behind(previous: char, next: Next) -> bool {
    if reads_next(previous) {
        return !next.closes(previous);
    }
    is_flank_space(previous) || QUOTE_OPENS_AFTER_CHARS.contains(previous)
}
