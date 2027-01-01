//! The readback of an authored-source candidate, with the titles C2-W-040 omits and the CR no line end keeps left out of
//! the comparison.

use super::check::line_end_text;
use super::node::{N, children, id, kind, span, text};
use super::state::Writer;
use super::{GroupReads, compare_group, node, reads_as};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};

/// How a source candidate reads. C2-W-161: an effective plus form counts only while another spelling remains.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Readback {
    Equal,
    PlusForm,
    Other,
}

/// C2-W-016: whether a comparison of the written lines can overlook lost line ends and blanks. A trial can bring back a
/// CR that the lines before it did not hold.
pub(super) fn may_miss_line_ends(w: &Writer<'_>) -> bool {
    !w.sources.line_ends.is_empty()
        || !w.sources.unread.is_empty()
        || w.lines.iter().any(|line| line.contains('\r'))
}

/// C2-W-040 omits just the title. Track the ancestors once so that
/// unrelated subtrees retain all the normal writer equivalences.
pub(super) struct OmittedTitles<'t> {
    doc: N<'t>,
    /// Whether the group is written without a blank line above it.
    first: bool,
    pub(super) owners: AddrSet<usize>,
    ancestors: AddrSet<usize>,
    quoted: Vec<std::ops::Range<usize>>,
    /// C2-W-016: the last text of the group where it ends in a CR, and the offset of that CR.
    pub(super) lost_cr: Option<(usize, usize)>,
}

/// The offset of the CR that ends `value`, with only blanks behind it.
fn last_cr(value: &str) -> Option<usize> {
    Some(
        value
            .trim_end_matches([' ', '\t'])
            .strip_suffix('\r')?
            .len(),
    )
}

impl<'t> OmittedTitles<'t> {
    pub(super) fn new((doc, group, first): (N<'t>, Arr<'t>, bool), owners: AddrSet<usize>) -> Self {
        let mut titles = Self {
            doc,
            first,
            owners,
            ancestors: AddrSet::default(),
            quoted: Vec::new(),
            lost_cr: line_end_text(group.last())
                .and_then(|last| Some((id(last), last_cr(text(last))?))),
        };
        if !titles.owners.is_empty() || titles.lost_cr.is_some() {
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
        if affected || self.loses_cr(n) {
            affected = true;
            self.ancestors.insert(id(n));
        }
        affected
    }

    pub(super) fn read(
        &self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        text: String,
        cache: GroupReads<'_>,
    ) -> Readback {
        let plus = !crate::block::plus::attached(&text).is_empty();
        if !cache.read(w, text, |w, doc| self.reads_back(w, group, doc))
            && !self.misses_line_ends(w, group, cache)
        {
            Readback::Other
        } else if plus {
            Readback::PlusForm
        } else {
            Readback::Equal
        }
    }

    /// C2-W-016: whether the written lines miss nothing but a CR at a line end, which no spelling keeps.
    fn misses_line_ends(&self, w: &mut Writer<'t>, group: Arr<'t>, cache: GroupReads<'_>) -> bool {
        if !self.owners.is_empty() || !may_miss_line_ends(w) {
            return false;
        }
        let mut round = cache.round();
        let check = compare_group(w, self.doc, group, self.first, &mut round);
        round.equal && check.known_losses == 0
    }

    fn reads_back(&self, w: &Writer<'_>, group: Arr<'_>, doc: V<'_>) -> bool {
        if self.ancestors.is_empty() {
            return reads_as(w, group, doc);
        }
        self.list_equal(w, group, children(doc))
    }

    /// Whether the CR is the one loss of the group behind `reported`.
    pub(super) fn only_cr_lost(&self, w: &Writer<'_>, reported: usize) -> bool {
        matches!(w.sp.losses.get(reported..), Some([loss]) if loss.node.is_some()
            && loss.node == self.lost_cr.map(|(node, _)| node))
    }

    fn loses_cr(&self, node: V<'_>) -> bool {
        self.lost_cr.is_some_and(|(lost, _)| lost == id(node))
    }

    /// The text that loses its CR, without the blanks before it.
    fn without_cr<'v>(&self, node: V<'v>) -> &'v str {
        let end = self.lost_cr.map(|(_, at)| at);
        let kept = end.and_then(|end| text(node).get(..end));
        kept.unwrap_or_default().trim_end_matches([' ', '\t'])
    }

    fn list_equal(&self, w: &Writer<'_>, expected: Arr<'_>, actual: Arr<'_>) -> bool {
        // A text of the CR alone leaves no node.
        let gone = expected
            .last()
            .is_some_and(|last| self.loses_cr(last) && self.without_cr(last).is_empty());
        expected.len() == actual.len() + usize::from(gone)
            && expected
                .iter()
                .zip(actual)
                .all(|(a, b)| self.equal(w, a, b))
    }

    fn equal(&self, w: &Writer<'_>, a: V<'_>, b: V<'_>) -> bool {
        if !self.ancestors.contains(&id(a)) {
            return super::compare::writer_equal(w, a, b);
        }
        if self.loses_cr(a) {
            return kind(b) == NodeKind::Text && self.without_cr(a) == text(b);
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
