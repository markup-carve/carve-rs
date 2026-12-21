//! Maximal runs of a doubled mark. A valid opener cannot have its own
//! mark immediately inside, so only the last two bytes can be escaped.
//! Shortening that run changes one leaf, independent of all other runs.
use super::intervals::{Effect, Interval, Scan};
use super::{Place, Scheduled};
use crate::lint::data_rules::writer::Round;
use crate::pair_marks::{Close, DoubleEdges, PairRule};

struct Marks {
    start: usize,
    end: usize,
    edges: DoubleEdges,
    shortened: bool,
}

impl Marks {
    fn open(&self, slot: usize, remaining: usize) -> Effect {
        // The loose scanner takes two bytes, skips one scalar of
        // content, and consumes the next two as a rejected closer.
        // Each complete group of five therefore leaves it empty.
        match remaining % 5 {
            0 | 1 => Effect::Empty,
            2 if self.can_report() => Effect::Open(slot),
            _ => Effect::Blocked,
        }
    }

    fn can_report(&self) -> bool {
        if self.end == self.start + 2 && self.edges.escaped {
            return false;
        }
        // Removed marks remain escaped inside a subsequent pair. The
        // double-star rule excludes those interior stars as well.
        if self.shortened {
            !self.edges.excludes_mark
        } else {
            !self.edges.follows_space
        }
    }

    fn interval(&self, slot: usize) -> Interval {
        let len = self.end - self.start;
        let empty = self.open(slot, len);
        let skip = matches!(self.edges.close, Close::Skip);
        let consumed = if skip { 4 } else { 2 };
        if len < consumed {
            let pending = if self.edges.excludes_mark {
                Effect::Blocked
            } else {
                Effect::Carry
            };
            return Interval {
                empty,
                pending,
                blocked: Effect::Blocked,
            };
        }
        let blocked = self.open(slot, len - consumed);
        let pending = if matches!(self.edges.close, Close::Report) {
            Effect::Report
        } else {
            blocked
        };
        Interval {
            empty,
            pending,
            blocked,
        }
    }
}

pub(super) struct Doubled {
    marks: Vec<Marks>,
    scan: Scan,
}

impl Doubled {
    pub(super) fn new(text: &str, rule: PairRule) -> Self {
        let mut marks = Vec::new();
        let mark = rule.mark().chars().next().unwrap_or_default();
        let mut found = text.match_indices(mark).peekable();
        while let Some((start, _)) = found.next() {
            let mut end = start + 1;
            while found.next_if(|&(at, _)| at == end).is_some() {
                end += 1;
            }
            marks.push(Marks {
                start,
                end,
                edges: rule.double_edges(text, start, end),
                shortened: false,
            });
        }
        let mut scan = Scan::new(marks.len());
        for (slot, run) in marks.iter().enumerate() {
            scan.set(slot, run.interval(slot));
        }
        Self { marks, scan }
    }

    fn advance(&mut self, slot: usize) -> Option<usize> {
        let run = self.marks.get_mut(slot)?;
        run.end -= 2;
        run.shortened = true;
        self.scan.set(slot, run.interval(slot));
        Some(run.end)
    }

    pub(super) fn schedule<'t>(
        mut self,
        shift: usize,
        places: &[Place<'t>],
        later: &mut Vec<Scheduled<'t>>,
    ) {
        let mut pairs = Vec::new();
        let mut round = Round(1);
        loop {
            self.scan.collect(1, Effect::Empty, &mut pairs);
            if pairs.is_empty() {
                break;
            }
            for (slot, _) in pairs.drain(..) {
                let Some(at) = self.advance(slot).and_then(|at| at.checked_sub(shift)) else {
                    continue;
                };
                if round.0 > 1 {
                    later.extend(
                        places
                            .get(at..at + 2)
                            .unwrap_or_default()
                            .iter()
                            .flatten()
                            .map(|&place| Scheduled {
                                round,
                                place,
                                closer: None,
                            }),
                    );
                }
            }
            round.0 += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pair_marks::scan;

    fn compare(mut text: String, rule: PairRule) {
        let mut projected = Doubled::new(&text, rule);
        let mut original: Vec<_> = (0..text.len()).collect();
        loop {
            let ranges = scan(&text, rule);
            let mut pairs = Vec::new();
            projected.scan.collect(1, Effect::Empty, &mut pairs);
            let actual: Vec<_> = pairs
                .into_iter()
                .filter_map(|(slot, _)| projected.advance(slot))
                .collect();
            let expected: Vec<_> = ranges
                .iter()
                .filter_map(|&(at, _)| original.get(at).copied())
                .collect();
            assert_eq!(actual, expected, "{text:?}");
            if ranges.is_empty() {
                break;
            }
            for (at, _) in ranges.into_iter().rev() {
                for i in [at + 1, at] {
                    text.insert(i, '\\');
                    original.insert(i, usize::MAX);
                }
            }
        }
    }

    #[test]
    fn doubled_intervals_follow_staggered_chains() -> Result<(), &'static str> {
        let mut text = String::new();
        for n in 1..=64 {
            text.push_str(&"~~a ".repeat(n));
            text.push_str("end~~. ");
        }
        let rule = PairRule::ALL
            .into_iter()
            .find(|r| r.mark() == "~~")
            .ok_or("missing loose tilde pair")?;
        compare(text, rule);
        Ok(())
    }

    #[test]
    fn doubled_intervals_match_sequential_scans() {
        for rule in PairRule::ALL
            .into_iter()
            .filter(|rule| rule.mark().len() == 2)
        {
            let mut state = 17_u32;
            for _ in 0..4096 {
                let mut text = String::new();
                for _ in 0..12 {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    text.push_str(match (state >> 12) % 7 {
                        0 => " ",
                        1 => "\\",
                        2 => "\t",
                        3 => "π",
                        4 => ".",
                        5 => "\u{b}",
                        _ => "x",
                    });
                    text.push_str(&rule.mark().repeat((state as usize >> 20) % 5));
                    if state & 1 != 0 {
                        text.extend(rule.mark().chars().next());
                    }
                }
                compare(text, rule);
            }
        }
    }
}
