//! C2-W-146 checks the spelling that survived C2-W-088 in its document context.
use super::node::{N, children, for_each_slot, id, kind, span, text};
use super::state::Writer;
use super::{
    GroupReads, SavedGroup, grammar, group_source, pairs, reads_as, stage_b, written_text,
};
use crate::ast::NodeKind;
use crate::view::Arr;

fn mark(b: u8) -> bool {
    matches!(
        b,
        b'<' | b'*' | b'/' | b'_' | b'~' | b'=' | b'{' | b':' | b'|'
    )
}

/// Escapes add backslashes but preserve the order of the possible first marks,
/// even where reading back coalesces adjacent text nodes.
#[derive(Default)]
struct Places<'t> {
    supplied: Vec<(N<'t>, usize)>,
    written: Vec<Option<usize>>,
    title_marks: Vec<usize>,
}

impl<'t> Places<'t> {
    fn supplied(&mut self, node: N<'t>) {
        if kind(node) == NodeKind::Text {
            self.supplied.extend(
                text(node)
                    .bytes()
                    .enumerate()
                    .filter(|&(_, b)| mark(b))
                    .map(|(i, _)| (node, i)),
            );
            return;
        }
        for_each_slot(node, true, &mut |kids, _, _| {
            for kid in kids {
                self.supplied(kid);
            }
        });
    }

    fn written(&mut self, node: N<'_>, source: &str, label: bool) {
        if kind(node) == NodeKind::Text {
            if let Some((start, end)) = span(node).filter(|_| !label)
                && let Some(raw) = source.get(start..end)
            {
                self.written.extend(
                    raw.bytes()
                        .enumerate()
                        .filter(|&(_, b)| mark(b))
                        .map(|(i, _)| Some(start + i)),
                );
            } else {
                // A joined cell has no position. A shortcut label also spells its key.
                self.written
                    .extend(text(node).bytes().filter(|&b| mark(b)).map(|_| None));
            }
            return;
        }
        // C2-B-120: the fence title is quoted plain text. Only the
        // readback knows whether it has a position the lint scan can use.
        if kind(node) == NodeKind::CodeBlock {
            for part in super::node::title(node).into_iter().flatten() {
                if let Some((start, end)) = span(part)
                    && let Some(raw) = source.get(start..end)
                {
                    for rule in crate::pair_marks::PairRule::ALL {
                        for (at, _) in crate::pair_marks::scan(raw, rule) {
                            self.title_marks
                                .extend(start + at..start + at + rule.mark().len());
                        }
                    }
                }
            }
        }
        let label = label
            || (matches!(kind(node), NodeKind::Link | NodeKind::Image)
                && grammar::content_label(node));
        for_each_slot(node, true, &mut |kids, _, _| {
            for kid in kids {
                self.written(kid, source, label);
            }
        });
    }

    fn requests(
        self,
        source: &str,
        offsets: &std::collections::HashMap<usize, usize>,
        requests: &mut pairs::Requests<'t>,
    ) {
        for (place, offset) in self.supplied.into_iter().zip(self.written) {
            let Some(at) = offset else { continue };
            if text(place.0).as_bytes().get(place.1) != source.as_bytes().get(at) {
                break;
            }
            match offsets.get(&at) {
                Some(1) => requests.asked.push(place),
                Some(&round) => requests.later.push((round, place)),
                None => {}
            }
        }
    }
}

fn requests<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    first: bool,
    reads: GroupReads<'_>,
    batch: bool,
) -> pairs::Requests<'t> {
    let mut requests = pairs::requests(w, group, batch);
    if requests.possible {
        let source = group_source(w, first);
        reads.lint_tree(w, source, group, first, |source, parsed, arena| {
            let mut places = Places::default();
            for n in children(parsed) {
                places.written(n, source, false);
            }
            let writable = places.written.iter().flatten().copied().collect();
            let mut offsets =
                crate::lint::data_rules::writer::marks(source, parsed, arena, &writable, batch);
            offsets.extend(places.title_marks.drain(..).map(|at| (at, 1)));
            if !offsets.is_empty() {
                for n in group {
                    places.supplied(n);
                }
                places.requests(source, &offsets, &mut requests);
            }
        });
    }
    requests
}

impl pairs::Requests<'_> {
    pub(super) fn select(&mut self, w: &Writer<'_>, limit: usize) -> usize {
        let mut depth = 1;
        for &(round, place) in &self.later {
            if round <= limit {
                depth = depth.max(round);
                self.asked.push(place);
            }
        }
        self.asked
            .retain(|(node, at)| w.escapes_of(node).binary_search(at).is_err());
        self.asked
            .sort_unstable_by_key(|(node, at)| (id(node), *at));
        self.asked.dedup_by_key(|(node, at)| (id(*node), *at));
        depth
    }
}

pub(super) fn finish<'t>(w: &mut Writer<'t>, group: Arr<'t>, first: bool, reads: GroupReads<'_>) {
    let first = first && !w.blank_first;
    // Carry the failed upper bound across successful retries. Repeating
    // the whole suffix after each prefix would exhaust the round budget.
    let mut failed: Option<usize> = None;
    for round in 0..16 {
        #[cfg(test)]
        super::PAIR_SCANS.with(|count| count.set(count.get() + 1));
        let limit = failed.map_or(usize::MAX, |depth| depth / 2);
        let mut marks = requests(w, group, first, reads, round > 0 && limit > 1);
        let depth = marks.select(w, limit);
        if marks.asked.is_empty() {
            return;
        }
        let saved = SavedGroup::new(w, group);
        let losses = w.sp.losses.len();
        pairs::apply(w, &marks.asked);
        let source = written_text(w, group, first);
        if !stage_b::may_parse(w, group, first) {
            saved.restore(w, w.sp.losses.len(), group);
            return;
        }
        if reads.read(w, source, |w, parsed| reads_as(w, group, parsed)) {
            failed = failed
                .and_then(|end| end.checked_sub(depth))
                .filter(|&n| n > 1);
            continue;
        }
        saved.restore(w, losses, group);
        if depth == 1 {
            return;
        }
        // A later failure must not discard an earlier successful round.
        failed = Some(depth);
    }
}

/// A fence quotes its whole title, including across adjacent text nodes.
pub(super) fn quoted_title(w: &Writer<'_>, code: N<'_>, value: &str) -> String {
    let mut marks = Vec::new();
    let mut start = 0;
    for node in super::node::title(code).into_iter().flatten() {
        marks.extend(w.escapes_of(node).iter().map(|offset| start + offset));
        start += text(node).len();
    }
    super::attrs::quoted_marks(value, false, false, &marks)
}

pub(super) fn extension_spelling(w: &Writer<'_>, node: N<'_>) -> Option<String> {
    use super::node::{list, plain_text, s, title};
    let source = node.get("source")?;
    let quoted = (|| {
        if s(source, "form") != Some("fence") {
            return None;
        }
        let value = s(source, "title")?;
        let code = list(node, "fallback")?.single()?;
        (kind(code) == NodeKind::CodeBlock && plain_text(title(code)?) == value)
            .then(|| quoted_title(w, code, value))
    })();
    super::extension::source_with_title(source, quoted)
}
