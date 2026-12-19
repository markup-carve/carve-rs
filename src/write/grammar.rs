//! Character and delimiter tests shared by the writer's spelling and repair passes.
use crate::ast::{NodeKind, SmartPunctuationKind};

include!(concat!(env!("OUT_DIR"), "/writer_gen.rs"));

pub fn label_padding(key: &str, before: &crate::chars::ByteSet) -> &'static str {
    if key.bytes().next().is_some_and(|b| before.has(b)) {
        " "
    } else {
        ""
    }
}

pub fn after_quote(value: &str) -> &str {
    let count = value
        .bytes()
        .take(QUOTE_BLANKS)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    &value[count..]
}

pub fn content_label(node: super::node::N<'_>) -> bool {
    super::node::s(node, "refForm").is_some_and(key_from_content)
}

pub fn trailing_code_run(node: super::node::N<'_>) -> bool {
    ends_code_run(super::node::kind(node))
        && (!CODE_END_NEEDS_NO_ATTRS || !super::node::has(node, "attrs"))
}

pub fn is_braced_mark(mark: u8) -> bool {
    crate::tables::BRACED_MARKS.as_bytes().contains(&mark)
}

pub fn comment_mark(key: &str) -> Option<u8> {
    match key.as_bytes() {
        &[byte::LBRACE, mark] if COMMENT_MARKS.has(mark) => Some(mark),
        _ => None,
    }
}

/// Links handle lone brackets in the label writer.
pub fn non_link_barrier(kind: NodeKind) -> bool {
    bracket_barrier(kind) && kind != NodeKind::Link
}

pub fn bracket_construct(kind: NodeKind) -> bool {
    bracket_barrier(kind) || matches!(kind, NodeKind::FootnoteRef | NodeKind::Image)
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

/// A block fence must be longer than every bare run in its body (C2-W-038).
#[derive(Clone, Copy)]
pub struct Fence {
    pub mark: u8,
    pub prefix: &'static str,
}

impl Fence {
    pub fn run(self, length: usize) -> String {
        char::from(self.mark)
            .to_string()
            .repeat(self.prefix.len().max(length))
    }

    pub fn around<'a>(self, lines: impl IntoIterator<Item = &'a str>) -> String {
        let mut longest = 0;
        for line in lines {
            let t = line.trim_matches([' ', '\t']);
            if t.bytes().all(|b| b == self.mark) {
                longest = longest.max(t.len());
            }
        }
        self.run(longest + 1)
    }
}

/// A potential ordered marker is deliberately broader than a valid list item.
pub fn alphanumeric_prefix(value: &str) -> usize {
    value.bytes().take_while(|&b| ORDERED_PREFIX.has(b)).count()
}

pub fn ordered_offset(value: &str) -> Option<usize> {
    let end = alphanumeric_prefix(value);
    let mark = value.as_bytes().get(end)?;
    crate::tables::WRITER_ORDERED_DELIMITERS
        .as_bytes()
        .contains(mark)
        .then_some(end)
}

/// C2-W-090: a shifted opener can land on tree markup. Fall back to
/// the text prefix, with a separate offset for a following tree dash.
pub fn prefix_offset(node: super::node::N<'_>) -> usize {
    if is_dash(node) { TREE_DASH_OFFSET } else { 0 }
}

pub fn is_dash(node: super::node::N<'_>) -> bool {
    super::node::kind(node) == NodeKind::SmartPunctuation
        && super::node::s(node, "source")
            .is_some_and(|src| !src.is_empty() && src.bytes().all(|b| b == byte::HYPHEN))
}

pub fn comparison_kind(name: &str) -> bool {
    use SmartPunctuationKind::{GreaterThanOrEqual, LessThanOrEqual, NotEqual};
    matches!(
        SmartPunctuationKind::from_name(name),
        Some(NotEqual | LessThanOrEqual | GreaterThanOrEqual)
    )
}

/// C2-W-125 compares the parsed kind and the source independently.
pub fn comparison(bytes: &[u8], at: usize) -> bool {
    let Some(pair) = bytes.get(at..at + 2) else {
        return false;
    };
    crate::tables::SMART_RUNS
        .iter()
        .any(|&(source, replaced, kind, _)| {
            replaced && source.as_bytes() == pair && comparison_kind(kind)
        })
}

/// C2-W-025, C2-B-040: an uppercase marker with a dot takes two spaces.
pub fn marker_gap(marker: &str) -> &'static str {
    if marker.ends_with(DOT)
        && marker
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
    {
        UPPER_GAP
    } else {
        MARKER_GAP
    }
}

pub fn hyphen_shift(value: &str) -> usize {
    if value.starts_with(HYPHEN_RUN) {
        HYPHEN_OFFSET
    } else {
        0
    }
}

pub fn hyphen_target(bytes: &[u8], at: usize) -> bool {
    let Some(start) = at.checked_sub(HYPHEN_OFFSET) else {
        return false;
    };
    bytes
        .get(start..)
        .is_some_and(|tail| tail.starts_with(HYPHEN_RUN.as_bytes()))
        && (start == 0 || bytes.get(start - 1) != Some(&byte::HYPHEN))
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

    #[test]
    fn fence_run_ignores_non_bare_lines() {
        for fence in [DIV_FENCE, CODE_FENCE, COMMENT_FENCE] {
            let bare = fence.run(5);
            let tagged = format!("{} title", fence.run(8));
            assert_eq!(fence.around([tagged.as_str()]), fence.prefix);
            assert_eq!(fence.around([format!(" \t{bare} ").as_str()]), fence.run(6));
        }
    }

    #[test]
    fn comparison_sources_are_only_the_three_inequalities() {
        for pair in ["!=", "<=", ">="] {
            assert!(comparison(pair.as_bytes(), 0));
        }
        for pair in ["==", "=>", "<-", "!", ""] {
            assert!(!comparison(pair.as_bytes(), 0));
        }
    }

    #[test]
    fn probe_sets_keep_distinct_contexts() {
        for b in 0..=u8::MAX {
            assert_eq!(CAP_MARKS.has(b), b"*/_=".contains(&b));
            assert_eq!(COMMENT_RESCUE.has(b), b"*/-=".contains(&b));
            assert_eq!(CROSSING.has(b), b"[`<{$:".contains(&b));
            assert_eq!(ALT_OPENERS.has(b), b"^(<`{".contains(&b));
            assert_eq!(PROBE_KEY.has(b), NAME.has(b) || matches!(b, b':' | b'.'));
            assert_eq!(
                PAIR_MARKS.has(b),
                crate::pair_marks::PairRule::ALL
                    .iter()
                    .any(|rule| rule.mark.as_bytes().first() == Some(&b))
            );
        }
        assert_eq!(LINT_CAPTION_START, CAPTION_START);
        assert_eq!(ordered_offset("2A9. text"), Some(3));
        assert_eq!(ordered_offset("2Ä9. text"), None);
    }

    #[test]
    fn partial_attributes_and_fragment_order() {
        assert!(class_or_id_next('λ') && class_or_id_next('.'));
        assert!(!class_or_id_next('{') && !class_or_id_next('}') && !class_or_id_next('\u{2003}'));
        assert!(fragment_key(0, 0, 9) < fragment_key(0, 1, 1));
        assert!(fragment_key(0, 1, 2) < fragment_key(1, 0, 1));
        assert!(fragment_key(0, 1, 1) < fragment_key(0, 1, 2));
    }

    #[test]
    fn padding_and_recovery_depend_on_role() {
        assert_eq!(label_padding("@key", &DEFINITION_PADDING), "");
        assert_eq!(label_padding("@key", &REFERENCE_PADDING), " ");
        for role in [&REFERENCE_PADDING, &DEFINITION_PADDING] {
            assert_eq!(label_padding("^key", role), " ");
            assert_eq!(label_padding("a^key", role), "");
        }
        assert_eq!(after_quote("  x"), " x");
        assert_eq!(after_quote("\t x"), " x");
        assert_eq!(after_quote("λ"), "λ");
        assert!(key_from_content("shortcut") && key_from_content("collapsed"));
        assert!(!key_from_content("full"));
    }

    #[test]
    fn bracket_and_code_edges_are_directional() {
        assert!(chain_opener(NodeKind::Image) && !bracket_barrier(NodeKind::Image));
        assert!(
            bracket_barrier(NodeKind::InlineExtension) && !chain_opener(NodeKind::InlineExtension)
        );
        assert!(starts_code_run(NodeKind::RawInline) && !ends_code_run(NodeKind::RawInline));
        assert!(ends_code_run(NodeKind::Math) && !starts_code_run(NodeKind::Math));
        assert!(caption_first(NodeKind::Line) && !caption_first(NodeKind::Heading));
        assert!(caption_continuation(NodeKind::DefinitionTerm));
    }
    #[test]
    fn writer_pair_modes_cover_single_and_doubled_marks() {
        use crate::pair_marks::{Mode, PairRule};
        let rules = PairRule::ALL.map(|r| (r.mark, r.mode, r.exclude_inner_mark));
        assert!(rules.contains(&("=", Mode::Highlight, None)));
        assert!(rules.contains(&("~", Mode::Strict, None)));
        assert!(rules.contains(&("_", Mode::Strict, None)));
        assert!(rules.contains(&("~~", Mode::Loose, None)));
        assert!(rules.contains(&("**", Mode::Loose, Some('*'))));
    }
}
