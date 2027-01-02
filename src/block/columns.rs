//! The column of an offset inside the quotes around it (C2-B-003 to C2-B-005).

use super::line::Cursor;
use super::shapes::{desc_mark, footnote_def, list_marker};

/// The zero-based column of byte `at` of `line`, counted from the last of at most `quotes` quote
/// marks. Tab stops count from the start of the line.
#[must_use]
pub(crate) fn column_in_quotes(line: &str, at: usize, quotes: usize) -> usize {
    // C2-B-165: a byte-order mark takes no column.
    let mut cursor = Cursor { pos: if line.starts_with('\u{feff}') { 3 } else { 0 }, ..Cursor::new(line, 0) };
    let mut origin = 0;
    let mut marks = 0;
    while marks < quotes {
        let mut next = cursor.after_blanks();
        let quote = next.peek_byte() == Some(b'>');
        if quote {
            next.bump();
            if next.peek_byte() == Some(b' ') {
                next.bump();
            }
        } else if let Some(content) = marker_content(&next) {
            next.bump_n(content - next.pos);
        } else {
            break;
        }
        if next.pos > at {
            break;
        }
        cursor = next;
        if quote {
            origin = cursor.col;
            marks += 1;
        }
    }
    cursor.bump_n(at.saturating_sub(cursor.pos));
    cursor.col.saturating_sub(origin)
}

/// Where the content behind the marker of an item, a description or a footnote starts.
/// A quote mark there stands on the marker line.
fn marker_content(c: &Cursor<'_>) -> Option<usize> {
    if let Some(marker) = list_marker(c) {
        return Some(marker.content);
    }
    if let Some((term, content, _)) = desc_mark(c) {
        return (!term).then_some(content);
    }
    footnote_def(c.rest()).map(|(_, after)| c.pos + after)
}

#[cfg(test)]
mod tests {
    use super::column_in_quotes;

    #[test]
    fn a_quote_mark_on_a_marker_line_is_the_origin() {
        for (line, at, quotes, column) in [
            ("- > - a", 4, 1, 0),
            ("  > - a", 4, 1, 0),
            ("- >  - a", 5, 1, 1),
            ("1. > > - a", 7, 2, 0),
            ("> - > - a", 6, 2, 0),
            ("-{.x} > - a", 8, 1, 0),
            ("- [>] > - a", 8, 1, 0),
            ("- \t> - a", 5, 1, 0),
            (": > - a", 4, 1, 0),
            ("[^é]: > - a", 9, 1, 0),
            ("- > - a", 0, 1, 0),
            ("- > - a", 2, 1, 2),
            ("- - a", 2, 1, 2),
            ("\u{feff}> - a", 5, 1, 0),
            ("\u{feff}- a", 3, 0, 0),
            ("é\ta", 3, 0, 4),
        ] {
            assert_eq!(column_in_quotes(line, at, quotes), column, "{line:?} {at} {quotes}");
        }
    }
}
