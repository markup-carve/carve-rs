//! The readback of an authored-source candidate, with the titles C2-W-040 omits left out of the comparison.

use super::node::{N, children, id, span};
use super::state::Writer;
use super::{GroupReads, node, reads_as};
use crate::view::{Arr, V};
use std::collections::HashSet;

/// How a source candidate reads. C2-W-161: an effective plus form counts only while another spelling remains.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Readback {
    Equal,
    PlusForm,
    Other,
}

/// C2-W-040 omits just the title. Track the ancestors once so that
/// unrelated subtrees retain all the normal writer equivalences.
pub(super) struct OmittedTitles {
    pub(super) owners: HashSet<usize>,
    ancestors: HashSet<usize>,
    quoted: Vec<std::ops::Range<usize>>,
}

impl OmittedTitles {
    pub(super) fn new(group: Arr<'_>, owners: HashSet<usize>) -> Self {
        let mut titles = Self {
            owners,
            ancestors: HashSet::new(),
            quoted: Vec::new(),
        };
        if !titles.owners.is_empty() {
            for node in group {
                titles.collect(node);
            }
            titles.quoted.sort_unstable_by_key(|r| r.start);
        }
        titles
    }

    fn collect(&mut self, n: N<'_>) -> bool {
        let mut affected = self.owners.contains(&id(n));
        if affected
            && let Some(title) = node::title(n)
            && let Some((start, _)) = title.first().and_then(span)
            && let Some((_, end)) = title.last().and_then(span)
        {
            self.quoted
                .push(start.saturating_sub(1)..end.saturating_add(1));
        }
        node::for_each_slot(n, false, &mut |kids, _, _| {
            for child in kids {
                affected |= self.collect(child);
            }
        });
        if affected {
            self.ancestors.insert(id(n));
        }
        affected
    }

    pub(super) fn read<'t>(
        &self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        text: String,
        cache: GroupReads<'_>,
    ) -> Readback {
        let plus = !crate::block::plus::attached(&text).is_empty();
        if !cache.read(w, text, |w, doc| self.reads_back(w, group, doc)) {
            Readback::Other
        } else if plus {
            Readback::PlusForm
        } else {
            Readback::Equal
        }
    }

    fn reads_back(&self, w: &Writer<'_>, group: Arr<'_>, doc: V<'_>) -> bool {
        if self.owners.is_empty() {
            return reads_as(w, group, doc);
        }
        self.list_equal(w, group, children(doc))
    }

    fn list_equal(&self, w: &Writer<'_>, expected: Arr<'_>, actual: Arr<'_>) -> bool {
        expected.len() == actual.len()
            && expected
                .iter()
                .zip(actual)
                .all(|(a, b)| self.equal(w, a, b))
    }

    fn equal(&self, w: &Writer<'_>, a: V<'_>, b: V<'_>) -> bool {
        if !self.ancestors.contains(&id(a)) {
            return super::compare::writer_equal(w, a, b);
        }
        let omitted = self.owners.contains(&id(a));
        let fields = node::result_fields(a);
        let mut count = 0;
        let mut same = true;
        a.each(&mut |key, value| {
            if (omitted && key == "title") || node::skipped_in(a, fields, key, false) {
                return;
            }
            count += 1;
            same = same
                && b.get(key)
                    .is_some_and(|other| self.field_equal(w, value, other));
        });
        let mut other = 0;
        let fields = node::result_fields(b);
        b.each(&mut |key, _| other += usize::from(!node::skipped_in(b, fields, key, false)));
        same && count == other
    }

    fn field_equal(&self, w: &Writer<'_>, a: V<'_>, b: V<'_>) -> bool {
        if let (Some(left), Some(right)) = (a.as_array(), b.as_array())
            && left.iter().any(|child| self.ancestors.contains(&id(child)))
        {
            return self.list_equal(w, left, right);
        }
        if a.is_object() && self.ancestors.contains(&id(a)) {
            return self.equal(w, a, b);
        }
        node::trees_equal(a, b)
    }

    pub(super) fn source(&self, raw: &str, start: usize, end: usize) -> Option<String> {
        if self.quoted.len() != self.owners.len() {
            return None;
        }
        let mut at = start;
        let mut text = String::new();
        for range in &self.quoted {
            let quoted = raw.get(range.clone())?;
            if !quoted.starts_with('"') || !quoted.ends_with('"') {
                return None;
            }
            text.push_str(raw.get(at..range.start)?.trim_end_matches([' ', '\t']));
            at = range.end;
        }
        text.push_str(raw.get(at..end)?);
        Some(text.replace("\r\n", "\n"))
    }
}
