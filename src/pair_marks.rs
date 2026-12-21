//! The five bare-pair lint readings shared with the canonical writer.
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Loose,
    Strict,
    Highlight,
}

/// A scan selected by the writer policy and resolved against the lint model.
#[derive(Clone, Copy)]
pub(crate) struct PairRule {
    mark: &'static str,
    mode: Mode,
    exclude_inner_mark: Option<char>,
    #[cfg(test)]
    id: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/writer_pairs_gen.rs"));

impl PairRule {
    pub(crate) fn is_highlight(self) -> bool {
        self.mode == Self::HIGHLIGHT.mode
    }

    pub(crate) fn rescan(self, text: &str, ranges: &[(usize, usize)]) -> bool {
        self.mark.len() == 1
            && ((self.mode == Mode::Highlight && text.contains("=<"))
                || (self.mode == Mode::Strict
                    && Self::ALL.iter().any(|pair| {
                        pair.mode == Mode::Loose
                            && pair.mark.starts_with(self.mark)
                            && text.contains(pair.mark)
                            && !scan(text, *pair).is_empty()
                    }))
                || ranges
                    .iter()
                    .any(|&(_, end)| can_open(text, self.mark, self.mode, end - 1)))
    }

    pub(crate) fn doubled_transition(self, text: &str, ranges: &[(usize, usize)]) -> bool {
        self.mode == Mode::Loose
            && ranges
                .first()
                .and_then(|&(_, end)| text.get(end..))
                .is_some_and(|tail| tail.contains(self.mark))
    }

    pub(crate) const fn mark(self) -> &'static str {
        self.mark
    }
}

fn next(text: &str, at: usize) -> Option<char> {
    text.get(at..)?.chars().next()
}
fn before(text: &str, at: usize) -> Option<char> {
    text.get(..at)?.chars().next_back()
}
pub(crate) fn escaped(text: &str, at: usize) -> bool {
    text.get(..at)
        .unwrap_or("")
        .bytes()
        .rev()
        .take_while(|ch| *ch == b'\\')
        .count()
        % 2
        == 1
}
fn joined(text: &str, mark: &str, mode: Mode, at: usize) -> bool {
    mode != Mode::Loose
        && next(text, at + mark.len()).is_some_and(|ch| {
            is_combining_mark(ch)
                || ch == '\u{200d}'
                || ('\u{fe00}'..='\u{fe0f}').contains(&ch)
                || ('\u{e0100}'..='\u{e01ef}').contains(&ch)
        })
}
fn zs(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\u{a0}' | '\u{1680}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    ) || ('\u{2000}'..='\u{200a}').contains(&ch)
}
fn edge_space(ch: char) -> bool {
    zs(ch) || matches!(ch, '\t' | '\n' | '\r' | '\u{c}' | '\u{b}')
}
fn closer_space(ch: char) -> bool {
    zs(ch) || matches!(ch, '\t' | '\n' | '\r')
}
fn operator_neighbor(ch: Option<char>) -> bool {
    ch.is_some_and(|ch| matches!(ch, '<' | '>' | '=' | '!'))
}
pub(crate) fn eligible_highlight(text: &str, at: usize) -> bool {
    !operator_neighbor(before(text, at)) && !operator_neighbor(next(text, at + 1))
}
fn can_open(text: &str, mark: &str, mode: Mode, at: usize) -> bool {
    if mode == Mode::Loose {
        return true;
    }
    if joined(text, mark, mode, at)
        || escaped(text, at)
        || (mode == Mode::Highlight && !eligible_highlight(text, at))
    {
        return false;
    }
    if before(text, at) == mark.chars().next() {
        return false;
    }
    let Some(after) = next(text, at + mark.len()) else {
        return false;
    };
    if edge_space(after) || mark.starts_with(after) {
        return false;
    }
    mark.len() == 2 || !before(text, at).is_some_and(char::is_alphanumeric)
}
/// A consumed closer can end the search without reporting a pair.
pub(crate) enum Close {
    Skip,
    Discard,
    Report,
}

fn can_close(text: &str, rule: PairRule, at: usize) -> bool {
    !before(text, at).is_some_and(closer_space)
        && !escaped(text, at)
        && !joined(text, rule.mark, rule.mode, at)
        && (rule.mode != Mode::Highlight || eligible_highlight(text, at))
}

/// Facts for a maximal sequence of doubled delimiter bytes. An escape
/// can shorten it only at its right edge, so its left context is fixed.
pub(crate) struct DoubleEdges {
    pub close: Close,
    pub escaped: bool,
    pub follows_space: bool,
    pub excludes_mark: bool,
}

impl PairRule {
    pub(crate) fn double_edges(self, text: &str, start: usize, end: usize) -> DoubleEdges {
        let close = if !can_close(text, self, start) {
            Close::Skip
        } else if before(text, start).is_some_and(edge_space) {
            Close::Discard
        } else {
            Close::Report
        };
        DoubleEdges {
            close,
            escaped: escaped(text, start),
            follows_space: next(text, end).is_some_and(edge_space),
            excludes_mark: self.exclude_inner_mark.is_some(),
        }
    }
}

/// Single-mark openers cannot precede another copy of the mark.
/// The remaining validity conditions depend only on the closer.
pub(crate) fn single_step(text: &str, rule: PairRule, at: usize) -> (bool, Close) {
    let opens = can_open(text, rule.mark, rule.mode, at);
    let close = if !can_close(text, rule, at) {
        Close::Skip
    } else if before(text, at) == rule.mark.chars().next()
        || before(text, at).is_some_and(edge_space)
        || next(text, at + rule.mark.len()).is_some_and(char::is_alphanumeric)
    {
        Close::Discard
    } else {
        Close::Report
    };
    (opens, close)
}

fn valid(text: &str, rule: PairRule, start: usize, end: usize) -> bool {
    let mark = rule.mark;
    let Some(inside) = text.get(start + mark.len()..end) else {
        return false;
    };
    let first = inside.chars().next();
    let last = inside.chars().next_back();
    if escaped(text, start)
        || inside.is_empty()
        || first.is_some_and(edge_space)
        || last.is_some_and(edge_space)
        || first == mark.chars().next()
        || last == mark.chars().next()
        || rule.exclude_inner_mark.is_some_and(|c| inside.contains(c))
    {
        return false;
    }
    mark.len() == 2
        || (!before(text, start).is_some_and(char::is_alphanumeric)
            && !next(text, end + mark.len()).is_some_and(char::is_alphanumeric))
}
/// Source byte ranges of bare pairs. The closer search ignores joined, escaped and space-prefixed candidates.
pub(crate) fn scan(text: &str, rule: PairRule) -> Vec<(usize, usize)> {
    scan_from(text, rule, 0)
}

/// The text before `from` is left context only: no mark in it opens a pair.
pub(crate) fn scan_from(text: &str, rule: PairRule, from: usize) -> Vec<(usize, usize)> {
    let PairRule { mark, mode, .. } = rule;
    let mut ranges = Vec::new();
    let mut at = from;
    while let Some(start) = text
        .get(at..)
        .and_then(|tail| tail.find(mark))
        .map(|p| p + at)
    {
        if !can_open(text, mark, mode, start) {
            at = start + mark.len();
            continue;
        }
        let after_opener = start + mark.len();
        let mut search = after_opener + next(text, after_opener).map_or(0, char::len_utf8);
        let end = loop {
            let Some(candidate) = text
                .get(search..)
                .and_then(|tail| tail.find(mark))
                .map(|p| p + search)
            else {
                return ranges;
            };
            if !can_close(text, rule, candidate) {
                search = candidate + mark.len();
                continue;
            }
            break candidate;
        };
        if valid(text, rule, start, end) {
            ranges.push((start, end + mark.len()));
        }
        at = end + mark.len();
    }
    ranges
}

/// Other openers that become eligible in turn when the first one is
/// escaped. No closer falls between them, so they all use the same end.
/// A double star cannot enclose another star.
pub(crate) fn shared_openers(
    text: &str,
    rule: PairRule,
    start: usize,
    end: usize,
) -> impl Iterator<Item = usize> + '_ {
    let mark = rule.mark;
    let from = start + mark.len();
    let close = end - mark.len();
    text.get(from..close)
        .filter(|_| rule.exclude_inner_mark.is_none())
        .into_iter()
        .flat_map(move |inside| inside.match_indices(mark))
        .map(move |(offset, _)| from + offset)
        .filter(move |&at| can_open(text, mark, rule.mode, at))
        .take_while(move |&at| valid(text, rule, at, close))
}

/// Resolve named examples through the same generated rules the writer uses.
#[cfg(test)]
fn pairs(text: &str, mark: &str, id: &str) -> Vec<(usize, usize)> {
    let rule = PairRule::ALL.into_iter().find(|r| r.id == id);
    assert_eq!(rule.map(PairRule::mark), Some(mark));
    rule.map_or_else(Vec::new, |r| scan(text, r))
}

#[cfg(test)]
#[test]
fn writer_pair_modes_cover_single_and_doubled_marks() {
    let rules = PairRule::ALL.map(|r| (r.mark, r.mode, r.exclude_inner_mark));
    assert!(rules.contains(&("=", Mode::Highlight, None)));
    assert!(rules.contains(&("~", Mode::Strict, None)));
    assert!(rules.contains(&("_", Mode::Strict, None)));
    assert!(rules.contains(&("~~", Mode::Loose, None)));
    assert!(rules.contains(&("**", Mode::Loose, Some('*'))));
}

#[cfg(test)]
mod tests {
    use super::pairs;

    #[test]
    fn only_catalog_edge_spaces_exclude_bare_pairs() {
        assert_eq!(
            pairs("~a\u{85}~", "~", "deprecated-bare-strike"),
            vec![(0, 5)]
        );
        assert!(pairs("~a\u{a0}~", "~", "deprecated-bare-strike").is_empty());
    }

    #[test]
    fn operator_equals_cannot_open_or_close_highlight() {
        let id = "deprecated-bare-highlight";
        for source in [
            "a<=>b, x <=> y",
            "f >=> g, f <=< g, x =>= y",
            "a =>b= c",
            "a =b=> c",
            "a !=b= c",
            "a =b=! c",
        ] {
            assert!(pairs(source, "=", id).is_empty(), "{source:?}");
        }
        assert_eq!(pairs("x =h= c", "=", id), vec![(2, 5)]);
    }
}

#[cfg(test)]
#[test]
fn generated_highlight_is_bound_to_the_highlight_mode() {
    let rule = PairRule::HIGHLIGHT;
    assert!(matches!(rule.mode, Mode::Highlight));
    assert_eq!(rule.id, "deprecated-bare-highlight");
    assert_eq!(scan("=x= !=y=", rule), vec![(0, 3)]);
}
