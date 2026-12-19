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
}
