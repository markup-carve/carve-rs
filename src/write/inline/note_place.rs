//! C2-W-088, C2-I-089: whether a text `^[` before an image opener still waits for its closer at the end of a text.

use super::ch;
use crate::write::grammar::{self, byte};

/// An image opener whose text starts as a footnote label.
const IMAGE_LABEL: &str = "![^";

/// Whether the text note opened in `value` is pending behind it. `None` where no note before an [`IMAGE_LABEL`] opens,
/// where a `]` ended it early, and where a literal attribute block can hold brackets that close nothing (C2-I-033).
/// `escapes`: the offsets that take a backslash, whose carets and brackets open nothing.
///
/// Such an opener takes the caret pair behind the text for the image where the caret is bare, so the bare candidate
/// reports it, and every bracket of its kind takes the backslash.
pub(super) fn is_note_pending(value: &str, escapes: &[usize]) -> Option<bool> {
    let (_, inside) = value.split_once(grammar::INLINE_NOTE)?;
    if !inside.contains(IMAGE_LABEL)
        || (value.contains(ch::LBRACE) && value.contains(['"', '\'', '=']))
    {
        return None;
    }
    let mut bytes = value.as_bytes().to_vec();
    let mut is_masked = false;
    for &at in escapes {
        if let Some(b) = bytes.get_mut(at)
            && matches!(*b, byte::CARET | byte::LBRACKET)
        {
            *b = b'!';
            is_masked = true;
        }
    }
    let mut scan = Scan::default();
    let mut at = 0;
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        if (is_masked || scan.depth == 0) && rest.starts_with(grammar::INLINE_NOTE.as_bytes()) {
            scan.depth = 1;
            at += grammar::INLINE_NOTE.len();
            continue;
        }
        at += scan.step(rest)?;
    }
    Some(scan.depth == 1 && !scan.is_crossed)
}

#[derive(Default)]
struct Scan {
    /// The open brackets, the one of the note included.
    depth: usize,
    /// A `[^ ]` without a label stood in the note. Its bracket is text, so its `]` can end the note (C2-I-087).
    has_blank_label: bool,
    /// A brace stood behind such a label.
    is_crossed: bool,
    /// No `]` stands behind the cursor, so a `[^` there has no label.
    has_no_closer: bool,
}

impl Scan {
    /// Reads the start of `rest` and gives how much. `None` for a `]` that ends the note.
    fn step(&mut self, rest: &[u8]) -> Option<usize> {
        if self.depth == 0 {
            return Some(1);
        }
        if let Some(label) = rest.strip_prefix(grammar::NOTE_REF.as_bytes())
            && !self.has_no_closer
        {
            // C2-I-076: the label runs to the next `]`, whatever stands in it.
            if let Some(end) = memchr::memchr(byte::RBRACKET, label) {
                self.has_blank_label |= label
                    .iter()
                    .take(end)
                    .all(|b| matches!(b, b' ' | b'\t' | b'\n'));
                return Some(grammar::NOTE_REF.len() + end + 1);
            }
            self.has_no_closer = true;
        }
        match rest.first() {
            Some(&byte::LBRACKET) => self.depth += 1,
            Some(&byte::RBRACKET) if self.depth == 1 => return None,
            Some(&byte::RBRACKET) => self.depth -= 1,
            Some(&byte::LBRACE) => self.is_crossed |= self.has_blank_label,
            _ => {}
        }
        Some(1)
    }
}
