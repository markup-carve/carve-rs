//! Doubled delimiters use the loose scanner, including its overlap and
//! interior-mark rules. Revisit only this run when a closer becomes free.
//! Independent runs must not consume one another's verification passes.
use super::{Place, Scheduled};
use crate::lint::data_rules::writer::Round;
use crate::pair_marks::{PairRule, scan, shared_openers};

pub(super) struct Doubled<'t> {
    text: String,
    places: Vec<Place<'t>>,
    rule: PairRule,
    round: Round,
}

impl<'t> Doubled<'t> {
    pub(super) fn new(text: &str, shift: usize, places: &[Place<'t>], rule: PairRule) -> Self {
        let mut aligned = vec![None; shift];
        aligned.extend_from_slice(places);
        aligned.resize(text.len(), None);
        Self {
            text: text.to_owned(),
            places: aligned,
            rule,
            round: Round(1),
        }
    }

    pub(super) fn schedule(
        mut self,
        mut ranges: Vec<(usize, usize)>,
        later: &mut Vec<Scheduled<'t>>,
    ) {
        while !ranges.is_empty() {
            // Until the first shared closer is released, every pair just
            // advances to its next opener. Jump across those rounds together.
            let steps = ranges
                .iter()
                .map(|&(start, end)| 1 + shared_openers(&self.text, self.rule, start, end).count())
                .min()
                .unwrap_or(1);
            let mut escapes = Vec::new();
            for (start, end) in ranges {
                let openers =
                    std::iter::once(start).chain(shared_openers(&self.text, self.rule, start, end));
                for (n, at) in openers.take(steps).enumerate() {
                    let round = Round(self.round.0 + n);
                    for i in at..at + self.rule.mark().len() {
                        if let Some(&Some(place)) = self.places.get(i) {
                            escapes.push(i);
                            if round.0 > 1 {
                                later.push(Scheduled {
                                    round,
                                    place,
                                    closer: None,
                                });
                            }
                        }
                    }
                }
            }
            if escapes.is_empty() {
                break;
            }
            self.advance(&escapes);
            self.round.0 += steps;
            ranges = scan(&self.text, self.rule);
        }
    }

    fn advance(&mut self, escapes: &[usize]) {
        let mut text = String::with_capacity(self.text.len() + escapes.len());
        let mut places = Vec::with_capacity(text.capacity());
        let mut from = 0;
        for &at in escapes {
            text.push_str(self.text.get(from..at).unwrap_or_default());
            places.extend_from_slice(self.places.get(from..at).unwrap_or_default());
            text.push('\\');
            places.push(None);
            from = at;
        }
        text.push_str(self.text.get(from..).unwrap_or_default());
        places.extend_from_slice(self.places.get(from..).unwrap_or_default());
        self.text = text;
        self.places = places;
    }
}
