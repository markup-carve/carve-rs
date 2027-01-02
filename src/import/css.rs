//! The pieces of a `style` attribute between its semicolons.

use super::declarations::css_space;
use std::borrow::Cow;
use std::ops::Range;

pub(super) struct StylePiece<'a> {
    pub text: &'a str,
    /// The piece without its comments.
    pub bare: Cow<'a, str>,
    /// The ranges of its comments in `text`.
    comments: Vec<Range<usize>>,
}

impl StylePiece<'_> {
    pub fn has_comment(&self) -> bool {
        !self.comments.is_empty()
    }

    /// The piece as `name: value`, its comments as written and the name around them in lower case.
    pub fn spaced(&self) -> String {
        let Some(mut colon) = self.bare.find(':') else {
            return self.text.trim_matches(css_space).to_string();
        };
        let slice = |from: usize, to: usize| self.text.get(from..to).unwrap_or("");
        let mut name = String::new();
        let mut from = 0;
        for comment in &self.comments {
            // `colon` counts from the start of the piece once the comments in front of it are added.
            if colon < comment.start {
                break;
            }
            name.push_str(&slice(from, comment.start).to_ascii_lowercase());
            name.push_str(slice(comment.start, comment.end));
            colon += comment.len();
            from = comment.end;
        }
        name.push_str(&slice(from, colon).to_ascii_lowercase());
        let value = slice(colon + 1, self.text.len());
        format!(
            "{}: {}",
            name.trim_matches(css_space),
            value.trim_matches(css_space)
        )
    }
}

struct Splitter<'a> {
    style: &'a str,
    pieces: Vec<StylePiece<'a>>,
    start: usize,
    /// The bare text of the open piece up to `from`, once a comment was cut out of it.
    cut: Option<String>,
    from: usize,
    comments: Vec<Range<usize>>,
}

impl<'a> Splitter<'a> {
    fn slice(&self, from: usize, to: usize) -> &'a str {
        self.style.get(from..to).unwrap_or("")
    }

    fn end_piece(&mut self, at: usize) {
        let text = self.slice(self.start, at);
        let bare = match self.cut.take() {
            Some(cut) => Cow::Owned(cut + self.slice(self.from, at)),
            None => Cow::Borrowed(text),
        };
        let comments = std::mem::take(&mut self.comments);
        self.pieces.push(StylePiece {
            text,
            bare,
            comments,
        });
        self.start = at + 1;
        self.from = at + 1;
    }

    /// Cuts the comment that opens at `at` out of the bare text and gives the offset behind it.
    fn cut_comment(&mut self, at: usize) -> usize {
        let before = self.slice(self.from, at);
        self.cut.get_or_insert_default().push_str(before);
        self.from = self
            .style
            .get(at + 2..)
            .and_then(|rest| rest.find("*/"))
            .map_or(self.style.len(), |end| at + 2 + end + 2);
        self.comments.push(at - self.start..self.from - self.start);
        self.from
    }
}

/// The offset behind the string that opens at `at`, or the end of an unclosed one.
fn quote_end(bytes: &[u8], at: usize) -> usize {
    let quote = bytes.get(at);
    let mut end = at + 1;
    while end < bytes.len() {
        match bytes.get(end) {
            Some(b'\\') => end += 1,
            byte if byte == quote => return end + 1,
            _ => {}
        }
        end += 1;
    }
    bytes.len()
}

/// C2-M-102, C2-M-122: the `style` split at each semicolon outside quotes, parentheses and comments. Data URLs hold
/// semicolons, and a comment opens only outside quotes and parentheses.
pub(super) fn style_pieces(style: &str) -> Vec<StylePiece<'_>> {
    let bytes = style.as_bytes();
    let mut splitter = Splitter {
        style,
        pieces: Vec::new(),
        start: 0,
        cut: None,
        from: 0,
        comments: Vec::new(),
    };
    let mut depth = 0usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = bytes.get(at + 1);
        at = match byte {
            b'\'' | b'"' => quote_end(bytes, at),
            b'/' if depth == 0 && next == Some(&b'*') => splitter.cut_comment(at),
            b';' if depth == 0 => {
                splitter.end_piece(at);
                at + 1
            }
            b'(' => {
                depth += 1;
                at + 1
            }
            b')' => {
                depth = depth.saturating_sub(1);
                at + 1
            }
            _ => at + 1,
        };
    }
    splitter.end_piece(style.len());
    splitter.pieces
}
