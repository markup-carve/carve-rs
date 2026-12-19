//! Character and delimiter tests shared by the writer's spelling and repair passes.
use crate::ast::NodeKind;

include!(concat!(env!("OUT_DIR"), "/writer_gen.rs"));

pub fn is_braced_mark(mark: u8) -> bool {
    crate::tables::BRACED_MARKS.as_bytes().contains(&mark)
}

pub fn comment_mark(key: &str) -> Option<u8> {
    match key.as_bytes() {
        &[byte::LBRACE, mark] if COMMENT_MARKS.has(mark) => Some(mark),
        _ => None,
    }
}

pub fn is_bracket(b: u8) -> bool {
    matches!(b, byte::LBRACKET | byte::RBRACKET)
}

pub fn joins(b: u8) -> bool {
    matches!(b, byte::ESCAPE | byte::TICK) || GLUED_SIGILS.has(b)
}

/// End of a code span, or the end of its opening run if there is no equal closer.
pub fn code_span_end(bytes: &[u8], at: usize) -> Result<usize, usize> {
    let run = |start| {
        bytes.get(start..).map_or(0, |tail| {
            tail.iter().take_while(|&&b| b == byte::TICK).count()
        })
    };
    let size = run(at);
    let mut next = at + size;
    while let Some(&b) = bytes.get(next) {
        if b != byte::TICK {
            next += 1;
            continue;
        }
        let length = run(next);
        if length == size {
            return Ok(next + length);
        }
        next += length;
    }
    Err(at + size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delimiter_forms_agree_with_the_parser() {
        for b in 0..=u8::MAX {
            let in_form = |form| {
                crate::tables::DELIMITERS
                    .iter()
                    .any(|&(mark, _, f)| f == form && mark == char::from(b))
            };
            assert_eq!(BARE.has(b), in_form("bare"));
            assert_eq!(is_braced_mark(b), in_form("braced"));
        }
    }

    #[test]
    fn bare_flanks_distinguish_words_spaces_and_edges() {
        for c in ['a', '7', 'λ', '٣'] {
            assert!(can_open(None, Some(c)));
            assert!(can_close(Some(c), None));
            assert!(!can_open(Some(c), Some('!')));
            assert!(!can_close(Some('!'), Some(c)));
        }
        for c in [' ', '\t', '\n', '\u{a0}'] {
            assert!(!can_open(None, Some(c)));
            assert!(!can_close(Some(c), None));
        }
    }

    #[test]
    fn code_closer_must_match_the_opening_run() {
        assert_eq!(code_span_end(b"x``a`b``z", 1), Ok(8));
        assert_eq!(code_span_end(b"``a```", 0), Err(2));
    }

    #[test]
    fn glued_prefixes_shift_the_escape_to_the_atom() {
        for (prefix, shift) in [(b"!", IMAGE_OFFSET), (b"^", INLINE_FOOTNOTE_OFFSET)] {
            assert_eq!(prefix.len(), shift);
            assert!(
                prefix
                    .iter()
                    .copied()
                    .all(|b| BRACKET_SIGILS.has(b) && joins(b))
            );
        }
        assert_eq!(MATH_DISPLAY_OFFSET, 2);
        assert!(joins(byte::MATH));
        assert!(!BRACKET_SIGILS.has(byte::MATH));
    }
}
