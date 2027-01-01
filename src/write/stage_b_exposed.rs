//! C2-W-088: the closers that the bulk candidate exposes by escaping their openers.

use super::super::node::{N, id, text};
use super::{Check, StageB};
use crate::write::grammar::byte;
use std::collections::HashMap;

impl<'t> StageB<'_, 't, '_> {
    /// Whether the group reads back once the closers that `verified` found are escaped too.
    pub(super) fn exposed_closers_read_back(&mut self, verified: &Check<'t>) -> bool {
        let freed: Vec<_> = (verified.escapes.iter().copied())
            .filter(|(node, at)| verified.closers.contains(&(id(*node), *at)))
            .collect();
        if freed.is_empty() || !self.exposes_closers(&freed) {
            return false;
        }
        for &(node, at) in &freed {
            self.w.add_escape(node, at);
        }
        self.write();
        if !self.may_parse() {
            return true;
        }
        self.compare();
        if self.round.equal {
            self.prune_verified_carets(&freed);
        }
        self.round.equal
    }

    /// C2-W-088: a closer that the escape of its braced opener earlier in the text leaves alone belongs to the bulk
    /// candidate. Any other repair, such as one behind an escaped `[`, belongs to the reported-openers-only fallback.
    fn exposes_closers(&self, freed: &[(N<'_>, usize)]) -> bool {
        let texts: HashMap<_, _> = (freed.iter())
            .map(|(node, _)| (id(*node), text(*node).as_bytes()))
            .collect();
        let mut first = HashMap::new();
        for &(node, at) in &self.w.reported.openers {
            let value = texts.get(&node).and_then(|value| value.get(at..));
            if let Some([byte::LBRACE, mark, ..]) = value {
                let start = first.entry((node, *mark)).or_insert(at);
                *start = (*start).min(at);
            }
        }
        freed.iter().all(|(node, at)| {
            let mark = text(*node).as_bytes().get(*at).copied();
            mark.filter(|mark| *mark != byte::RBRACKET)
                .and_then(|mark| first.get(&(id(*node), mark)))
                .is_some_and(|start| start < at)
        })
    }
}
