//! C2-W-146 checks the spelling that survived C2-W-088 in its document context.
use super::node::{N, children, id, kind, span, text};
use super::state::Writer;
use super::{
    GroupReads, SavedGroup, grammar, group_source, pairs, reads_as, stage_b, written_text,
};
use crate::ast::{ExtensionForm, NodeKind};
use crate::lint::data_rules::writer::{Interactions, Round, Schedule, SourceOffset};
use crate::view::Arr;

fn mark(b: u8) -> bool {
    matches!(
        b,
        b'<' | b'*' | b'/' | b'_' | b'~' | b'=' | b'{' | b':' | b'|'
    )
}

use super::pairs::TextOffset;

/// Escapes add backslashes but preserve the order of the possible first marks,
/// even where reading back coalesces adjacent text nodes.
#[derive(Default)]
struct Places<'t> {
    aligned: bool,
    contents: Vec<std::ops::Range<usize>>,
    brackets: crate::hash::AddrMap<SourceOffset, usize>,
    spellings: std::collections::VecDeque<pairs::Spelling>,
    titles: std::collections::VecDeque<pairs::Spelling>,
    supplied: Vec<Option<(N<'t>, TextOffset)>>,
    written: Vec<Option<SourceOffset>>,
    title_marks: Vec<SourceOffset>,
    tables: std::cell::OnceCell<crate::api::layout::ScannedTables>,
    joined: crate::hash::AddrMap<usize, Vec<SourceOffset>>,
}

impl<'t> Places<'t> {
    fn collect_group(&mut self, group: Arr<'t>, requests: &pairs::Requests<'t>) {
        for n in group {
            self.supplied(n, &requests.fallbacks);
        }
    }

    fn supplied(&mut self, node: N<'t>, fallbacks: &crate::hash::AddrSet<usize>) {
        if kind(node) == NodeKind::Text {
            self.supplied.extend(
                text(node)
                    .bytes()
                    .enumerate()
                    .filter(|&(_, b)| mark(b))
                    .map(|(i, _)| Some((node, TextOffset(i)))),
            );
            return;
        }
        let fallback = !fallbacks.is_empty() && fallbacks.contains(&id(node));
        if !fallback && pairs::fixed_inline(node) {
            return;
        }
        pairs::written_slots(node, fallback, |kids, projection| {
            if projection == pairs::Projection::PlainTitle {
                super::node::plain_parts(kids, &mut |part, value| {
                    let writable = kind(part) == NodeKind::Text;
                    self.supplied.extend(
                        value
                            .bytes()
                            .enumerate()
                            .filter(|&(_, b)| mark(b))
                            .map(|(i, _)| writable.then_some((part, TextOffset(i)))),
                    );
                });
                return;
            }
            for kid in kids {
                self.supplied(kid, fallbacks);
            }
        });
    }

    fn written(&mut self, node: N<'_>, source: &str, label: bool, owner: Option<usize>) {
        if !self.aligned {
            return;
        }
        if kind(node) == NodeKind::Text {
            let from = self.written.len();
            self.written_marks(node, source, label);
            if let Some(owner) = owner {
                self.brackets.extend(
                    self.written
                        .iter()
                        .skip(from)
                        .flatten()
                        .map(|&at| (at, owner)),
                );
            }
            return;
        }
        if pairs::alignment_slot(node) && self.stored_body(node, source, label) {
            return;
        }
        if kind(node) == NodeKind::Table {
            self.table(node, source);
        }
        if kind(node) == NodeKind::CodeBlock && !self.written_title(node, source, label) {
            return;
        }
        let label = label
            || (matches!(kind(node), NodeKind::Link | NodeKind::Image)
                && grammar::content_label(node));
        let owner = if grammar::bracket_construct(kind(node)) {
            Some(id(node))
        } else {
            owner
        };
        pairs::written_slots(node, false, |kids, _| {
            self.record_content(node, kids);
            for kid in kids {
                self.written(kid, source, label, owner);
            }
        });
    }

    fn written_marks(&mut self, node: N<'_>, source: &str, label: bool) {
        if let Some((start, end)) = span(node).filter(|_| !label)
            && let Some(raw) = source.get(start..end)
        {
            self.written.extend(
                raw.bytes()
                    .enumerate()
                    .filter(|&(_, b)| mark(b))
                    .map(|(i, _)| Some(SourceOffset(start + i))),
            );
        } else if let Some(marks) = self.joined.remove(&id(node)) {
            self.written.extend(marks.into_iter().map(Some));
        } else {
            // A shortcut label also spells its key.
            self.written
                .extend(text(node).bytes().filter(|&b| mark(b)).map(|_| None));
        }
    }

    // A block slot starts a new inline scan. Inline descendants share
    // that scan, including its bracket groups and depth limit.
    fn record_content(&mut self, node: N<'_>, kids: Arr<'_>) {
        if super::inline::is_inline_node(kind(node))
            || (kind(node) == NodeKind::CellParagraph && span(node).is_none())
        {
            return;
        }
        if let Some(first) = kids.first()
            && super::inline::is_inline_node(kind(first))
            && let Some((start, _)) = span(first)
            && let Some((_, end)) = kids.last().and_then(span)
        {
            self.contents.push(start..end);
        }
    }

    fn stored_body(&mut self, node: N<'_>, source: &str, label: bool) -> bool {
        match self.spellings.pop_front() {
            Some(pairs::Spelling::Children) => return false,
            Some(pairs::Spelling::Stored) => {
                if let Some(caption) = super::node::caption(node) {
                    self.written(caption, source, label, None);
                }
            }
            // Keep the known prefix at an unexpected readback slot.
            None => self.aligned = false,
        }
        true
    }

    // A stored extension title without corresponding fallback text is
    // fixed source. Skip its marks on both sides, preserving the caption.
    fn written_title(&mut self, node: N<'_>, source: &str, label: bool) -> bool {
        if super::node::title(node).is_none() {
            return true;
        }
        match self.titles.pop_front() {
            Some(pairs::Spelling::Children) => {
                self.fence_title(node, source);
                return true;
            }
            Some(pairs::Spelling::Stored) => {
                if let Some(caption) = super::node::caption(node) {
                    self.written(caption, source, label, None);
                }
            }
            None => self.aligned = false,
        }
        false
    }

    // C2-B-120: the fence title is quoted plain text. Only the
    // readback knows whether it has a position the lint scan can use.
    fn fence_title(&mut self, node: N<'_>, source: &str) {
        for part in super::node::title(node).into_iter().flatten() {
            if let Some((start, end)) = span(part)
                && let Some(raw) = source.get(start..end)
            {
                for rule in crate::pair_marks::PairRule::ALL {
                    for (at, _) in crate::pair_marks::scan(raw, rule) {
                        self.title_marks
                            .extend((start + at..start + at + rule.mark().len()).map(SourceOffset));
                    }
                }
            }
        }
    }

    // C2-A-158 omits positions for the text merged across cell pieces.
    // Reuse the layout walk's physical fragments and child boundaries.
    fn table(&mut self, table: N<'_>, source: &str) {
        use crate::api::layout::{ScannedTables, group_rows};
        let Some((start, end)) = span(table) else {
            return;
        };
        // A pair escape can expose a literal attribute even on a row
        // without tags. Both requests need the physical fragment map.
        if !source.get(start..end).is_some_and(|raw| {
            raw.contains('{')
                || raw.lines().any(|line| {
                    line.split_once('<')
                        .is_some_and(|(_, rest)| rest.contains('>'))
                })
        }) {
            return;
        }
        let rows = || {
            children(table)
                .iter()
                .flat_map(children)
                .filter(|n| kind(*n) == NodeKind::TableRow)
        };
        if rows().all(|row| children(row).iter().all(|cell| span(cell).is_some())) {
            return;
        }
        let tables = self.tables.get_or_init(|| ScannedTables::new(source));
        let Some(found) = tables.find(start, end) else {
            return;
        };
        let mut data = std::borrow::Cow::Borrowed(found);
        if crate::tree::table::has_marks(&data.rows) {
            crate::tree::table::join_span_pieces(
                &mut data.to_mut().rows,
                &group_rows(children(table)),
            );
        }
        for (row, raw) in rows().zip(&data.rows) {
            for (cell, origin) in children(row).iter().zip(&raw.cells) {
                if origin.joined {
                    let pieces: Vec<_> = origin
                        .pieces
                        .iter()
                        .filter_map(|p| {
                            let raw = source.get(p.start..p.end)?;
                            let left = raw.trim_start_matches([' ', '\t']);
                            let start = p.end - left.len();
                            let len = left.trim_end_matches([' ', '\t']).len();
                            (len > 0).then_some((start, start + len))
                        })
                        .collect();
                    // C2-B-223: each continuation fragment has its own
                    // stack, even when its text node spans several rows.
                    self.contents.extend(pieces.iter().map(|&(a, b)| a..b));
                    self.joined.extend(joined_marks(source, &pieces, cell));
                }
            }
        }
    }

    // A pair inside an attribute key or value can expose the same following
    // line warning as an inline text rule. Project both in written coordinates.
    fn pair_schedule(&self, requests: &pairs::Requests<'_>) -> Schedule {
        let rounds = requests.rounds();
        self.supplied
            .iter()
            .zip(&self.written)
            .filter_map(|(&place, &offset)| {
                let (node, at) = place?;
                Some((offset?, *rounds.get(&(id(node), at))?))
            })
            .collect()
    }

    fn project(
        &mut self,
        w: &mut Writer<'_>,
        group: Arr<'t>,
        source: &str,
        parsed: N<'_>,
        batch: bool,
        requests: &mut pairs::Requests<'t>,
    ) {
        let writable = self.written.iter().flatten().copied().collect();
        let project = source.contains('{') && batch && !requests.asked.is_empty();
        let dynamic = !requests.singles.is_empty();
        if project || dynamic {
            self.collect_group(group, requests);
        }
        let mut pairs = if project {
            self.pair_schedule(requests)
        } else {
            Schedule::new()
        };
        let tables = &self.tables;
        let marks = |pairs: &Schedule| {
            crate::lint::data_rules::writer::marks(source, parsed, &writable, batch, pairs, tables)
        };
        let (mut offsets, complete) = marks(&pairs);
        // Pair and text requests are simultaneous. An unprojected
        // warning can reject a round containing a later pair.
        if !complete {
            requests.later.clear();
        } else if dynamic
            && self.schedule_singles(source, &offsets, requests)
            && source.contains('{')
        {
            // Newly active pairs can invalidate an attribute, exposing
            // a line warning or an autolink before the next tag.
            pairs = self.pair_schedule(requests);
            offsets = marks(&pairs).0;
        }
        offsets.extend(self.title_marks.drain(..).map(|at| (at, Round(1))));
        if !offsets.is_empty() {
            if !project && !dynamic {
                self.collect_group(group, requests);
            }
            self.requests(source, &offsets, requests);
        }
        if complete {
            let mut checks = Interactions {
                source,
                offsets: &offsets,
                pairs: &pairs,
                writable: &writable,
                brackets: &self.brackets,
                charge: &mut |text| {
                    super::compare::count_read(w, text);
                    !super::check::exhausted(w)
                },
            };
            requests.stop_at_interaction(&mut checks, &self.contents);
        }
    }

    fn schedule_singles(
        &self,
        source: &str,
        offsets: &Schedule,
        requests: &mut pairs::Requests<'t>,
    ) -> bool {
        let mut rounds = requests.rounds();
        rounds.extend(
            self.mapped(source)
                .filter_map(|((node, at), offset)| Some(((id(node), at), *offsets.get(&offset)?))),
        );
        let before = requests.later.len();
        requests.schedule_singles(&rounds);
        requests.later.len() != before
    }

    fn mapped(&self, source: &str) -> impl Iterator<Item = ((N<'t>, TextOffset), SourceOffset)> {
        self.supplied
            .iter()
            .copied()
            .zip(self.written.iter().copied())
            .filter_map(|(place, offset)| Some((place?, offset?)))
            .take_while(|&((node, local), at)| {
                text(node).as_bytes().get(local.0) == source.as_bytes().get(at.0)
            })
    }

    fn requests(&self, source: &str, offsets: &Schedule, requests: &mut pairs::Requests<'t>) {
        for (place, at) in self.mapped(source) {
            match offsets.get(&at) {
                Some(Round(1)) => requests.asked.push(place),
                Some(&round) => requests.later.push(pairs::Scheduled {
                    round,
                    place,
                    closer: None,
                }),
                None => {}
            }
        }
    }
}

fn joined_marks(
    source: &str,
    pieces: &[(usize, usize)],
    cell: N<'_>,
) -> Vec<(usize, Vec<SourceOffset>)> {
    let Some(para) = children(cell).single() else {
        return Vec::new();
    };
    let kids: Vec<_> = children(para).iter().collect();
    let (content, starts) = super::facts::wrap_content(source, pieces, &kids);
    let ranges = super::facts::child_ranges(&content, &starts, pieces, &kids);
    let mut out = Vec::new();
    for (node, range) in kids.into_iter().zip(ranges) {
        let Some((a, b)) = range else { continue };
        if kind(node) != NodeKind::Text || span(node).is_some() {
            continue;
        }
        let Some(raw) = content.get(a..b) else {
            continue;
        };
        let marks = raw
            .bytes()
            .enumerate()
            .filter(|&(_, b)| mark(b))
            .map(|(offset, _)| {
                let at = a + offset;
                let index = starts
                    .partition_point(|&start| start <= at)
                    .checked_sub(1)?;
                Some(SourceOffset(
                    pieces.get(index)?.0 + (at - starts.get(index)?),
                ))
            })
            .collect::<Option<Vec<_>>>();
        if let Some(marks) = marks {
            out.push((id(node), marks));
        }
    }
    out
}

fn requests<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    first: bool,
    reads: GroupReads<'_>,
    batch: bool,
) -> pairs::Requests<'t> {
    let mut requests = pairs::requests(w, group, batch);
    let read = match requests.marks {
        pairs::Marks::None => false,
        pairs::Marks::OpenColon => w.lines.iter().any(|line| line.contains(":::")),
        pairs::Marks::Possible => true,
    };
    if read {
        #[cfg(test)]
        super::LINT_READS.with(|count| count.set(count.get() + 1));
        let source = group_source(w, first);
        let verified = reads.lint_tree(w, source, group, first, |w, source, parsed| {
            let mut places = Places {
                aligned: true,
                spellings: std::mem::take(&mut requests.spellings),
                titles: std::mem::take(&mut requests.titles),
                ..Places::default()
            };
            for n in children(parsed) {
                places.written(n, source, false, None);
            }
            places.project(w, group, source, parsed, batch, &mut requests);
        });
        if !verified {
            return pairs::Requests::default();
        }
        if super::check::exhausted(w) {
            if let Some(first) = group.first() {
                super::refuse_repair(w, first);
            }
            return pairs::Requests::default();
        }
    } else if !requests.singles.is_empty() {
        requests.schedule_singles(&requests.rounds());
    }
    requests.keep_openers();
    requests.drop_authored(w, group);
    requests
}

impl<'t> pairs::Requests<'t> {
    /// C2-W-088: a leaf block taken from its source keeps its bytes.
    fn drop_authored(&mut self, w: &Writer<'_>, group: Arr<'t>) {
        let leaves = &w.authored_leaves.contents;
        if leaves.is_empty() {
            return;
        }
        let texts = stage_b::texts_inside(group, |node| leaves.contains_key(&id(node)));
        self.asked.retain(|(node, _)| !texts.contains(&id(*node)));
        self.later.retain(|item| !texts.contains(&id(item.place.0)));
    }

    fn schedule_singles(&mut self, rounds: &crate::hash::AddrMap<(usize, TextOffset), Round>) {
        for run in &self.singles {
            run.schedule(rounds, &mut self.later);
        }
    }

    fn rounds(&self) -> crate::hash::AddrMap<(usize, TextOffset), Round> {
        let mut rounds = crate::hash::AddrMap::default();
        for &(node, at) in &self.asked {
            rounds.insert((id(node), at), Round(1));
        }
        for item in &self.later {
            let (node, at) = item.place;
            rounds
                .entry((id(node), at))
                .and_modify(|r| *r = (*r).min(item.round))
                .or_insert(item.round);
        }
        rounds
    }

    fn stop_at_interaction(
        &mut self,
        checks: &mut Interactions<'_>,
        contents: &[std::ops::Range<usize>],
    ) {
        if !self.later.is_empty()
            && checks.source.contains('{')
            && let Some(limit) = checks.limit(contents)
        {
            self.later.retain(|item| item.round <= limit);
        }
    }

    // Once the shared closer is escaped, the remaining openers no longer
    // form pairs. A mark in the very same round still sees the closer.
    fn keep_openers(&mut self) {
        if self.later.iter().all(|item| item.closer.is_none()) {
            return;
        }
        let rounds = self.rounds();
        self.later.retain(|item| {
            item.closer.is_none_or(|(node, at)| {
                rounds
                    .get(&(id(node), at))
                    .is_none_or(|&round| round >= item.round)
            })
        });
    }

    pub(super) fn select(&mut self, w: &Writer<'_>, limit: Round) -> Vec<(N<'t>, TextOffset)> {
        let mut asked = if self.later.is_empty() {
            std::mem::take(&mut self.asked)
        } else {
            self.asked.clone()
        };
        asked.extend(
            self.later
                .iter()
                .filter_map(|item| (item.round <= limit).then_some(item.place)),
        );
        asked.retain(|(node, at)| w.escapes_of(node).binary_search(&at.0).is_err());
        asked.sort_unstable_by_key(|(node, at)| (id(node), *at));
        asked.dedup_by_key(|(node, at)| (id(*node), *at));
        asked
    }

    // A speculative batch can reach a mark that changes the readback. Bisect
    // that same ordered set of requests without spending a fresh lint round
    // on every rejected probe. Only successful prefixes change the spelling.
    fn apply_prefix(
        &mut self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        first: bool,
        reads: GroupReads<'_>,
    ) -> bool {
        let mut accepted = 0;
        let mut trial = self
            .later
            .iter()
            .map(|item| item.round.0)
            .max()
            .unwrap_or(1);
        let mut rejected = trial + 1;
        while accepted + 1 < rejected {
            let asked = self.select(w, Round(trial));
            if asked.is_empty() {
                return accepted != 0;
            }
            let prior = self.has_loss.then(|| group_source(w, first));
            let saved = SavedGroup::new(w, group);
            let losses = w.sp.losses.len();
            pairs::apply(w, &asked);
            let source = written_text(w, group, first);
            if !stage_b::may_parse(w, group, first) {
                w.settlement.repaired = true;
                saved.restore(w, w.sp.losses.len(), group);
                return false;
            }
            let same = reads.read(w, source, |w, parsed| {
                let Some(before) = prior else {
                    return Some(reads_as(w, group, parsed));
                };
                // Stage B already reported a loss. Compare with the settled
                // spelling, for example the joined code span of C2-W-112.
                let mut equal = false;
                reads
                    .lint_tree(w, before, group, first, |_, _, old| {
                        equal = super::node::lists_equal(children(old), children(parsed));
                    })
                    .then_some(equal)
            });
            let Some(same) = same else {
                w.settlement.repaired = true;
                saved.restore(w, w.sp.losses.len(), group);
                return false;
            };
            if same {
                accepted = trial;
            } else {
                w.settlement.repaired = true;
                saved.restore(w, losses, group);
                rejected = trial;
            }
            trial = usize::midpoint(accepted, rejected);
        }
        accepted != 0
    }
}

pub(super) fn finish<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    first: bool,
    reads: GroupReads<'_>,
    has_loss: bool,
) {
    let first = first && !w.blank_first;
    for round in 0..16 {
        #[cfg(test)]
        super::PAIR_SCANS.with(|count| count.set(count.get() + 1));
        let mut next = requests(w, group, first, reads, round > 0);
        next.has_loss |= has_loss;
        if !next.apply_prefix(w, group, first, reads) {
            return;
        }
    }
    w.settlement.repaired = true;
}

/// A fence quotes its whole title, including across adjacent text nodes.
pub(super) fn quoted_title(w: &Writer<'_>, code: N<'_>, value: &str) -> String {
    let mut marks = Vec::new();
    let mut start = 0;
    if let Some(title) = super::node::title(code) {
        super::node::plain_parts(title, &mut |node, part| {
            marks.extend(w.escapes_of(node).iter().map(|offset| start + offset));
            start += part.len();
        });
    }
    super::attrs::quoted_marks(value, false, false, &marks)
}

pub(super) fn extension_spelling(w: &Writer<'_>, node: N<'_>) -> Option<String> {
    use super::node::{list, plain_text, s, title};
    let source = node.get("source")?;
    let quoted = (|| {
        if pairs::source_form(source) != Some(ExtensionForm::Fence) {
            return None;
        }
        let value = s(source, "title")?;
        let code = list(node, "fallback")?.single()?;
        (kind(code) == NodeKind::CodeBlock && plain_text(title(code)?) == value)
            .then(|| quoted_title(w, code, value))
    })();
    super::extension::source_with_title(source, quoted)
}
