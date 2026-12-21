//! A later escape can hide an autolink or a braced pair that appeared
//! when an earlier request broke a literal attribute (C2-W-146).
use super::{Round, Schedule, SourceOffset, attributes};
use crate::hash::AddrSet;
use std::ops::Range;

pub(crate) struct Interactions<'a> {
    pub source: &'a str,
    pub offsets: &'a Schedule,
    pub pairs: &'a Schedule,
    pub writable: &'a AddrSet<SourceOffset>,
    pub brackets: &'a crate::hash::AddrMap<SourceOffset, usize>,
    pub charge: &'a mut dyn FnMut(&str) -> bool,
}

// The segment stays opaque up to its first escape. An intact suffix
// retains its protection even when an enclosing attribute is broken.
struct Segment {
    start: usize,
    end: usize,
    exposed: Round,
}

impl Segment {
    fn visible_at(segments: &[Self], at: usize) -> Round {
        let n = segments.partition_point(|part| part.start <= at);
        segments
            .get(..n)
            .and_then(|before| before.last())
            .filter(|part| at < part.end)
            .map_or(Round(0), |part| part.exposed)
    }
}

impl Interactions<'_> {
    pub fn limit(&mut self, contents: &[Range<usize>]) -> Option<Round> {
        let mut exposures = Vec::new();
        let mut limit = None;
        for (start, attribute) in attributes(self.source, self.writable) {
            self.attribute(attribute, start, &mut exposures, &mut limit);
        }
        if exposures.is_empty() {
            return limit;
        }
        exposures.sort_unstable_by_key(|part| part.start);
        for content in contents {
            let from = exposures.partition_point(|part| part.start < content.start);
            let end = exposures.partition_point(|part| part.start < content.end);
            if from < end
                && let Some(events) = exposures.get(from..end)
            {
                self.check_content(content, events, &mut limit);
            }
        }
        limit
    }

    fn escape(&self, pos: usize) -> Option<Round> {
        let at = SourceOffset(pos);
        self.offsets
            .get(&at)
            .into_iter()
            .chain(self.pairs.get(&at))
            .copied()
            .min()
    }

    // A nested suffix can remain intact after an outer value fails.
    // Walking inside out gives each segment the earliest escape in
    // its innermost protecting attribute, including the opening brace.
    fn attribute(
        &self,
        text: &str,
        start: usize,
        exposures: &mut Vec<Segment>,
        limit: &mut Option<Round>,
    ) {
        let mut first = Round(usize::MAX);
        let mut end = text.len();
        for from in crate::lint::data_attrs::suffix::starts(text)
            .into_iter()
            .rev()
        {
            let mut last_link = Round(0);
            let mut delimiter = false;
            for i in from..end {
                let b = text.as_bytes().get(i);
                if matches!(b, Some(b'{' | b'}')) {
                    delimiter |= braced_mark(text, i);
                }
                if let Some(round) = self.escape(start + i) {
                    first = first.min(round);
                    if b == Some(&b'<') && crate::inline::angle(text, i).is_some() {
                        last_link = last_link.max(round);
                    }
                }
            }
            if first < last_link {
                *limit = Some(first.min(limit.unwrap_or(first)));
            }
            if delimiter {
                exposures.push(Segment {
                    start: start + from,
                    end: start + end,
                    exposed: first,
                });
            }
            end = from;
        }
    }

    // A block group can contain several independent delimiter stacks.
    // Use one complete inline content, including code between text runs
    // and literal closers beyond the last attribute. All its positions
    // must reflect the same round, even those exposed in an earlier one.
    fn check_content(
        &mut self,
        content: &Range<usize>,
        events: &[Segment],
        limit: &mut Option<Round>,
    ) {
        let Some(raw) = self.source.get(content.clone()) else {
            return;
        };
        let (through, last) = self.last_candidate(raw, content.start, events);
        let mut rounds: Vec<_> = events
            .iter()
            .filter_map(|part| {
                (part.start < through && part.exposed < last).then_some(part.exposed)
            })
            .collect();
        rounds.sort_unstable();
        rounds.dedup();
        if rounds.len() > 1 && self.only_empty_pairs(raw, content.start, events) {
            return;
        }
        for round in rounds {
            if limit.is_some_and(|stop| stop <= round) {
                break;
            }
            if self.hides_pair(raw, content.start, round) {
                *limit = Some(round);
                break;
            }
        }
    }

    // C2-I-007: even writable marks can pair only within the same
    // bracket construct. A new pair needs a change before its closer
    // and a later escape at one of its endpoints to hide it.
    fn last_candidate(&self, raw: &str, start: usize, events: &[Segment]) -> (usize, Round) {
        let mut open = std::collections::BTreeMap::new();
        let mut last = Round(0);
        let mut through = 0;
        for (i, brace) in raw.match_indices(['{', '}']) {
            let at = if brace == "{" {
                i + 1
            } else {
                i.saturating_sub(1)
            };
            let Some(&mark) = raw.as_bytes().get(at) else {
                continue;
            };
            // Opaque code and link destinations cannot provide an endpoint.
            if !crate::tables::BRACED_MARKS.as_bytes().contains(&mark)
                || !self.writable.contains(&SourceOffset(start + at))
            {
                continue;
            }
            let escape = self.escape(start + at);
            if Segment::visible_at(events, start + i) >= escape.unwrap_or(Round(usize::MAX)) {
                continue;
            }
            let key = (self.brackets.get(&SourceOffset(start + at)), mark);
            let escape = escape.unwrap_or(Round(0));
            if brace == "{" {
                if !raw
                    .get(i + 2..)
                    .and_then(|s| s.chars().next())
                    .is_some_and(crate::chars::is_joining)
                {
                    let latest = open.entry(key).or_insert(Round(0));
                    *latest = (*latest).max(escape);
                }
            } else if let Some(&earlier) = open.get(&key) {
                through = start + i;
                last = last.max(earlier).max(escape);
            }
        }
        (through, last)
    }

    // C2-I-061: glued delimiters cancel each other. At the depth
    // cap the opener can be refused, leaving its closer free to pair
    // with an earlier opener (C2-I-118). Prove there is always room
    // before omitting those reads. Count every possible bracket and
    // bare opener, even when it is actually closed or inside code.
    fn only_empty_pairs(&self, raw: &str, start: usize, events: &[Segment]) -> bool {
        let mut depth = raw.matches(['[', '*', '/']).count();
        let mut changes = Vec::new();
        for (i, brace) in raw.match_indices(['{', '}']) {
            if !braced_mark(raw, i) {
                continue;
            }
            if brace == "}" {
                if !self.consumed_closer(raw, start, i, events) {
                    return false;
                }
            } else if !self.glued(raw, start, i, events) {
                let from = Segment::visible_at(events, start + i);
                let until = self.escape(start + i + 1).unwrap_or(Round(usize::MAX));
                if from < until {
                    changes.push((from, true));
                    changes.push((until, false));
                }
            }
        }
        // A removed opener frees its slot before another appears in
        // the same round. Every empty pair needs one temporary slot.
        changes.sort_unstable();
        for (_, opens) in changes {
            if opens {
                depth += 1;
            } else {
                depth = depth.saturating_sub(1);
            }
            if depth >= crate::tables::INLINE_DEPTH {
                return false;
            }
        }
        depth < crate::tables::INLINE_DEPTH
    }

    fn consumed_closer(&self, raw: &str, start: usize, i: usize, events: &[Segment]) -> bool {
        // In {M} the mark belongs to the opening token, even at
        // the depth cap. It cannot also start a closing token.
        if let Some(at) = i.checked_sub(2)
            && raw.as_bytes().get(at) == Some(&b'{')
        {
            return !crate::pair_marks::escaped(raw, at) && self.escape(start + at).is_none();
        }
        i.checked_sub(3)
            .is_some_and(|at| self.glued(raw, start, at, events))
    }

    fn glued(&self, raw: &str, start: usize, i: usize, events: &[Segment]) -> bool {
        let Some([b'{', left, right, b'}']) = raw.as_bytes().get(i..i + 4) else {
            return false;
        };
        left == right
            && !crate::pair_marks::escaped(raw, i)
            && (start + i..start + i + 3).all(|at| self.escape(at).is_none())
            && Segment::visible_at(events, start + i) == Segment::visible_at(events, start + i + 3)
    }

    fn hides_pair(&mut self, raw: &str, start: usize, round: Round) -> bool {
        let mut spelling = String::with_capacity(raw.len());
        let mut later = AddrSet::default();
        for (i, ch) in raw.char_indices() {
            if let Some(escape) = self.escape(start + i) {
                if escape <= round {
                    spelling.push('\\');
                } else if crate::tables::BRACED_MARKS.contains(ch) {
                    later.insert(spelling.len());
                }
            }
            spelling.push(ch);
        }
        let mut hidden = false;
        if !later.is_empty() {
            // C2-W-010 counts these reads against the same document
            // budget as whole-group repairs. Stop on a refused read.
            if !(self.charge)(&spelling) {
                return true;
            }
            crate::inline::braced_pairs(&spelling, |open, close| {
                hidden |= later.contains(&open) || later.contains(&close);
            });
        }
        hidden
    }
}

fn braced_mark(text: &str, i: usize) -> bool {
    let bytes = text.as_bytes();
    let mark = if bytes.get(i) == Some(&b'{') {
        bytes.get(i + 1)
    } else {
        i.checked_sub(1).and_then(|at| bytes.get(at))
    };
    mark.is_some_and(|b| crate::tables::BRACED_MARKS.as_bytes().contains(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projected_reads(depth: usize, fragment: &str) -> (usize, Option<Round>) {
        let mut source = "{+.".repeat(depth);
        let mut offsets = Schedule::new();
        let mut pairs = Schedule::new();
        for n in 1..=crate::tables::INLINE_DEPTH + 1 {
            let at = source.len();
            source.push_str("{k=<b>");
            source.push_str(fragment);
            source.push(' ');
            offsets.insert(SourceOffset(at + 3), Round(n));
            pairs.insert(SourceOffset(at + 7), Round(n + 1));
        }
        let writable = (0..source.len()).map(SourceOffset).collect();
        let mut reads = 0;
        let mut checks = Interactions {
            source: &source,
            offsets: &offsets,
            pairs: &pairs,
            writable: &writable,
            brackets: &crate::hash::AddrMap::default(),
            charge: &mut |_| {
                reads += 1;
                true
            },
        };
        let content = 0..source.len();
        let limit = checks.limit(std::slice::from_ref(&content));
        (reads, limit)
    }

    #[test]
    fn empty_pairs_below_the_depth_cap_need_no_projected_reads() {
        for depth in [0, crate::tables::INLINE_DEPTH - 2] {
            let (reads, limit) = projected_reads(depth, "{_.{__}");
            assert!(limit.is_none());
            assert_eq!(reads, 0);
        }
        let (reads, limit) = projected_reads(crate::tables::INLINE_DEPTH - 1, "{_.{__}");
        assert!(limit == Some(Round(1)));
        assert_eq!(reads, 1);
    }

    #[test]
    fn one_mark_cannot_supply_both_braced_tokens() {
        let (reads, limit) = projected_reads(0, "{_}");
        assert!(limit.is_none());
        assert_eq!(reads, 0);
    }
}
