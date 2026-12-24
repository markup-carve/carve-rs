//! The pieces of a `style` attribute between its semicolons.

use std::borrow::Cow;

/// Whether `/*` outside quotes and parentheses opens a comment or is text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Comments {
    /// C2-M-102.
    Text,
    /// C2-M-122: a semicolon in a comment ends no declaration.
    Skipped,
}

pub(super) struct StylePiece<'a> {
    pub text: &'a str,
    /// The piece without its comments.
    pub bare: Cow<'a, str>,
}

struct Splitter<'a> {
    style: &'a str,
    pieces: Vec<StylePiece<'a>>,
    start: usize,
    /// The bare text of the open piece up to `from`, once a comment was cut out of it.
    cut: Option<String>,
    from: usize,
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
        self.pieces.push(StylePiece { text, bare });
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

/// The `style` split at each semicolon outside quotes and parentheses, which data URLs hold.
pub(super) fn style_pieces(style: &str, comments: Comments) -> Vec<StylePiece<'_>> {
    let bytes = style.as_bytes();
    let mut splitter = Splitter {
        style,
        pieces: Vec::new(),
        start: 0,
        cut: None,
        from: 0,
    };
    let mut depth = 0usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = bytes.get(at + 1);
        at = match byte {
            b'\'' | b'"' => quote_end(bytes, at),
            b'/' if depth == 0 && comments == Comments::Skipped && next == Some(&b'*') => {
                splitter.cut_comment(at)
            }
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
