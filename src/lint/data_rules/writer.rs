//! C2-W-146 runs a fixed subset of the generated lint programs on a group
//! already parsed by the writer. Neither catalog switches nor controls apply.
use super::{Expr, Records, Subject, compiled, run_rule};
use crate::diagnostic::Diagnostic;
use crate::lint::{TreeNodes, data_model::TreeFacts, lines, walk::Walk};
use crate::pair_marks::TextRule;
use crate::source::Source;
use crate::view::V;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, hash_map::Entry};

// The writer needs source positions only. Run the same generated programs
// without constructing paths or bucketing every line for the full catalog.
fn line_marks(records: &Records<'_>, out: &mut Vec<Diagnostic>) {
    let rules = &compiled().rules;
    for (index, line) in records.lines.iter().enumerate() {
        let mut check = |id: TextRule| {
            if let Some(rule) = rules.get(id as usize) {
                run_rule(
                    (rule, u64::MAX),
                    records,
                    Subject::Line(index),
                    index,
                    out,
                    &String::new,
                );
            }
        };
        if line
            .text
            .split_once('<')
            .is_some_and(|(_, rest)| rest.contains('>'))
        {
            check(TextRule::BareHtmlTag);
        }
        if line.body().starts_with('|') {
            check(TextRule::TableShapedParagraph);
        }
        if line.text.contains('{') || line.text.contains(":::") || line.text.contains("~~~") {
            check(TextRule::BlockMarkerAsText);
        }
    }
}

fn inline_marks(records: &Records<'_>, out: &mut Vec<Diagnostic>) {
    let rules = &compiled().rules;
    for at in 0..records.ranges.len() {
        let Some(record) = records.text_run(at) else {
            continue;
        };
        let mut check = |id: TextRule| {
            if let Some(rule) = rules.get(id as usize) {
                run_rule(
                    (rule, u64::MAX),
                    records,
                    Subject::Inline(&record),
                    record.line_index,
                    out,
                    &String::new,
                );
            }
        };
        if record
            .text()
            .as_bytes()
            .windows(2)
            .any(|p| matches!(p, [b'*' | b'/' | b'_' | b'~' | b'=', b'{']))
        {
            check(TextRule::EmphasisMarkerBeforeAttributes);
        }
        if record.text().contains(['*', '/']) {
            check(TextRule::UnclosedInlineEmphasis);
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(crate) struct SourceOffset(pub usize);

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Round(pub usize);

pub(crate) type Schedule = HashMap<SourceOffset, Round>;

/// Only text runs, never the formed spans of emphasis-marker-before-attributes case two.
pub(crate) fn marks(
    source: &str,
    tree: V<'_>,
    writable: &crate::hash::AddrSet<SourceOffset>,
    batch: bool,
    pairs: &Schedule,
) -> (Schedule, bool) {
    if writable.is_empty() {
        return (Schedule::new(), true);
    }
    let arena = crate::Arena::new();
    let parsed = Source::original_text(source);
    let Walk {
        ranges,
        holders,
        values,
        ..
    } = Walk::for_writer(tree, &arena, source);
    // Joined rows are block-only records. They cannot be line leaves
    // or inline text runs (C2-W-150 and C2-A-158).
    let model = lines::lines(source, &ranges);
    let nodes = TreeNodes {
        values: &values,
        joined: Vec::new(),
        made: RefCell::default(),
    };
    let records = Records::new(
        source,
        &parsed,
        &ranges,
        &holders,
        &nodes,
        &model,
        TreeFacts::default(),
        Vec::new(),
    );
    collect(&records, writable, batch, &model, &nodes, pairs)
}

fn collect(
    records: &Records<'_>,
    writable: &crate::hash::AddrSet<SourceOffset>,
    batch: bool,
    model: &[lines::Line],
    nodes: &TreeNodes<'_, '_>,
    pairs: &Schedule,
) -> (Schedule, bool) {
    let mut out = Vec::new();
    line_marks(records, &mut out);
    inline_marks(records, &mut out);
    out.retain(|d| {
        d.pos
            .is_some_and(|p| writable.contains(&SourceOffset(p.start_offset as usize)))
    });
    let mut marks = HashMap::new();
    for finding in &out {
        if let Some(pos) = finding.pos {
            marks.insert(SourceOffset(pos.start_offset as usize), Round(1));
        }
    }
    let complete = batch && out.iter().all(chain_rule);
    if complete && (!out.is_empty() || !pairs.is_empty()) {
        let mut chains = Chains {
            marks: &mut marks,
            writable,
        };
        chains.tags(records, &out);
        if out
            .iter()
            .any(|d| TextRule::from_code(d.code) == Some(TextRule::UnclosedInlineEmphasis))
        {
            chains.delimiters(records, model, nodes);
        }
        chains.attribute_lines(records, model, nodes, pairs);
    }
    (marks, complete)
}

fn chain_rule(d: &Diagnostic) -> bool {
    match TextRule::from_code(d.code) {
        Some(
            TextRule::BareHtmlTag | TextRule::UnclosedInlineEmphasis | TextRule::BlockMarkerAsText,
        ) => true,
        Some(TextRule::EmphasisMarkerBeforeAttributes | TextRule::TableShapedParagraph) | None => {
            false
        }
    }
}

struct Chains<'a> {
    marks: &'a mut Schedule,
    writable: &'a crate::hash::AddrSet<SourceOffset>,
}

/// Only a literal brace can start a block whose contents are writable.
/// In particular, code spans can contain arbitrary attribute lookalikes.
pub(crate) fn attributes<'a>(
    source: &'a str,
    writable: &crate::hash::AddrSet<SourceOffset>,
) -> impl Iterator<Item = (usize, &'a str)> {
    crate::lint::data_attrs::forget_value_runs();
    let mut scan = crate::lint::data_attrs::BlockScan::default();
    let mut end = 0;
    source.match_indices('{').filter_map(move |(start, _)| {
        if start < end || !writable.contains(&SourceOffset(start)) || crate::pair_marks::escaped(source, start) {
            return None;
        }
        end = scan.extent(source, start)?;
        Some((start, source.get(start..end)?))
    })
}

/// An opener can precede the attribute that protects its closer. Retain
/// the intervening source and scan all projected segments together.
pub(crate) fn interaction_limit(
    source: &str,
    writable: &crate::hash::AddrSet<SourceOffset>,
    offsets: &Schedule,
    pairs: &Schedule,
) -> Option<Round> {
    let mut projection = BracedProjection::default();
    let last = pairs.values().copied().max().unwrap_or(Round(0));
    let mut limit = None;
    for (start, attribute) in attributes(source, writable) {
        let (link, brace) = interaction(attribute, start, offsets, pairs);
        if let Some(round) = link {
            limit = Some(round.min(limit.unwrap_or(round)));
        }
        if let Some(round) = brace.filter(|&round| round < last) {
            projection.through(source, start + attribute.len(), offsets, pairs, round);
        }
    }
    projection.limit(limit)
}

#[derive(Default)]
struct BracedProjection {
    from: usize,
    spelling: String,
    later: Schedule,
    exposed: Schedule,
}

impl BracedProjection {
    // Each byte is projected once, at the exposure of the next closer.
    fn through(
        &mut self,
        source: &str,
        end: usize,
        offsets: &Schedule,
        pairs: &Schedule,
        exposed: Round,
    ) {
        let Some(segment) = source.get(self.from..end) else {
            return;
        };
        for (i, ch) in segment.char_indices() {
            let at = SourceOffset(self.from + i);
            let pair = pairs.get(&at);
            if offsets.get(&at).is_some_and(|&r| r <= exposed) || pair.is_some_and(|&r| r <= exposed) {
                self.spelling.push('\\');
            } else if let Some(&round) = pair {
                self.later.insert(SourceOffset(self.spelling.len()), round);
            }
            self.spelling.push(ch);
        }
        self.from = end;
        self.exposed.insert(SourceOffset(self.spelling.len() - 2), exposed);
    }

    fn limit(&self, mut limit: Option<Round>) -> Option<Round> {
        if self.later.is_empty() {
            return limit;
        }
        crate::inline::braced_pairs(&self.spelling, |open, close| {
            let Some(&round) = self.exposed.get(&SourceOffset(close)) else {
                return;
            };
            for at in [open, close] {
                if self.later.get(&SourceOffset(at)).is_some_and(|&r| round < r) {
                    limit = Some(round.min(limit.unwrap_or(round)));
                }
            }
        });
        limit
    }
}

/// A later link can have a narrower protecting block than an earlier
/// one. Walk the valid suffixes inside out, visiting each byte once.
fn interaction(
    attribute: &str,
    start: usize,
    offsets: &Schedule,
    pairs: &Schedule,
) -> (Option<Round>, Option<Round>) {
    let can_close = attribute
        .as_bytes()
        .last_chunk::<2>()
        .is_some_and(|[mark, _]| crate::tables::BRACED_MARKS.as_bytes().contains(mark));
    if !attribute.contains('<') && !can_close {
        return (None, None);
    }
    let mut first = Round(usize::MAX);
    let mut end = attribute.len();
    let mut limit = None;
    let mut exposed = None;
    for from in crate::lint::data_attrs::suffix::starts(attribute).into_iter().rev() {
        let mut last_link = Round(0);
        for i in from..end {
            let at = SourceOffset(start + i);
            if let Some(&round) = offsets.get(&at) {
                first = first.min(round);
                if attribute.as_bytes().get(i) == Some(&b'<') && crate::inline::angle(attribute, i).is_some() {
                    last_link = last_link.max(round);
                }
            }
            if let Some(&round) = pairs.get(&at) {
                first = first.min(round);
            }
        }
        // Only a request inside the innermost valid suffix can expose
        // the final brace. An earlier opener can lie outside that suffix.
        exposed.get_or_insert(first);
        if first < last_link {
            limit = Some(first);
        }
        end = from;
    }
    (limit, exposed.filter(|_| can_close))
}

// A masked tag can supply the closing angle of an unfinished tag to
// its left. Only the segment since the preceding angle needs testing.
// Stand in for the masked suffix with a non-angle byte and its closer.
fn earlier_tag(prefix: &str, pattern: &crate::lint::data_runtime::Pattern) -> Option<usize> {
    let at = prefix.rfind(['<', '>'])?;
    prefix.get(at..)?.strip_prefix('<')?;
    // A declaration can consume the candidate angle. Preserve the
    // complete prefix of this match for the anchored pattern, including
    // any run of angles before the declaration. Ordinary nested openers
    // need only their own fragment, keeping long chains linear.
    let before = prefix.get(..at)?;
    let from = if before.ends_with("<!") || before.ends_with("<!-") {
        0
    } else {
        at
    };
    let probe = format!("{}\0>", prefix.get(from..)?);
    let tag = pattern.re.captures(&probe)?.name("tag")?;
    (tag.start() + from == at).then_some(at)
}

impl Chains<'_> {
    // Lint reports one tag per line. Once its angle is masked the same
    // pattern can pick up an earlier opener or proceed past the closer.
    fn tags(&mut self, records: &Records<'_>, out: &[Diagnostic]) {
        let Some(rule) = compiled().rules.get(TextRule::BareHtmlTag as usize) else {
            return;
        };
        let Some(Expr::All(terms)) = &rule.when else {
            return;
        };
        let Some(Expr::Matches {
            pattern: Some(pattern),
            ..
        }) = terms.last()
        else {
            return;
        };
        'line: for finding in out.iter().filter(|d| d.code == rule.id) {
            let Some(pos) = finding.pos else { continue };
            let line = &records.lines[records.positions().line_of(pos.start_offset as usize)];
            let text = line.text;
            let mut start = pos.start_offset as usize - line.start;
            let mut end = pos.end_offset as usize - line.start;
            let mut round = 1;
            let mut from = 0;
            while let Some(tail) = text.get(end..) {
                while let Some(local) = text.get(from..start).and_then(|s| earlier_tag(s, pattern))
                {
                    let prev = from + local;
                    let at = SourceOffset(line.start + prev);
                    if !self.writable.contains(&at) {
                        continue 'line;
                    }
                    round += 1;
                    self.marks.insert(at, Round(round));
                    start = prev;
                }
                let Some(tag) = pattern.re.captures(tail).and_then(|c| c.name("tag")) else {
                    break;
                };
                from = end;
                start = end + tag.start();
                let at = line.start + start;
                if !self.writable.contains(&SourceOffset(at)) {
                    break;
                }
                round += 1;
                self.marks.insert(SourceOffset(at), Round(round));
                end += tag.end();
            }
        }
    }

    // Masking punctuation inside an attribute value can turn an otherwise
    // valid attribute line into a block-marker warning in the following
    // round. Include that request before trying a longer prefix.
    fn attribute_lines(
        &mut self,
        records: &Records<'_>,
        model: &[lines::Line],
        nodes: &TreeNodes<'_, '_>,
        pairs: &Schedule,
    ) {
        if !records.source.contains('{') {
            return;
        }
        let mut rounds = HashMap::new();
        let mut projected = Vec::new();
        for (index, (line, record)) in model.iter().zip(&records.lines).enumerate() {
            let text = record.text;
            let escaped = self
                .attribute_escape(text, line.start, pairs)
                .map(|(round, value)| {
                    rounds.insert(index, round);
                    value
                });
            projected.push(lines::Line {
                text: line.text.clone(),
                escaped: escaped.or_else(|| line.escaped.clone()),
                start: line.start,
                content: line.content,
            });
        }
        if rounds.is_empty() {
            return;
        }
        let shadow = Records::new(
            records.source,
            records.positions(),
            records.ranges,
            records.holders,
            nodes,
            &projected,
            TreeFacts::default(),
            Vec::new(),
        );
        let mut possible = Vec::new();
        line_marks(&shadow, &mut possible);
        for d in possible
            .iter()
            .filter(|d| TextRule::from_code(d.code) == Some(TextRule::BlockMarkerAsText))
        {
            let Some(pos) = d.pos else { continue };
            let at = pos.start_offset as usize;
            if let Some(&round) = rounds.get(&records.positions().line_of(at))
                && self.writable.contains(&SourceOffset(at))
            {
                self.marks
                    .entry(SourceOffset(at))
                    .or_insert(Round(round.0 + 1));
            }
        }
    }

    fn attribute_escape(
        &self,
        text: &str,
        start: usize,
        pairs: &Schedule,
    ) -> Option<(Round, String)> {
        let from = text.find('{')?;
        if !self.writable.contains(&SourceOffset(start + from))
            || !lines::valid_attribute_line(&text[from..])
        {
            return None;
        }
        let (round, at) = text
            .bytes()
            .enumerate()
            .skip(from + 1)
            .filter_map(|(i, _)| {
                let key = SourceOffset(start + i);
                let round = self
                    .marks
                    .get(&key)
                    .into_iter()
                    .chain(pairs.get(&key))
                    .min()?;
                Some((*round, i))
            })
            .min()?;
        let mut value = text.to_owned();
        value.replace_range(at..=at, "\\\0");
        Some((round, value))
    }

    // Only the last delimiter in a raw text run can be unclosed. Ask the
    // same rule which runs qualify if later lines and runs no longer block
    // them. Its raw text, body start, URL and slash exclusions still apply.
    fn delimiters(
        &mut self,
        records: &Records<'_>,
        model: &[lines::Line],
        nodes: &TreeNodes<'_, '_>,
    ) {
        let masked: Vec<_> = model
            .iter()
            .map(|line| lines::Line {
                // The reverse walk answers every later-delimiter lookup.
                // Keep raw line bounds and the body column, but expose no
                // suffix to the model to rescan for each separate text run.
                text: line.text.clone(),
                escaped: Some(String::new()),
                start: line.start,
                content: line.content.or_else(|| {
                    Some(crate::lint::data_model::quoted_start_pub(
                        &line.text,
                        usize::MAX,
                    ))
                }),
            })
            .collect();
        let shadow = Records::new(
            records.source,
            records.positions(),
            records.ranges,
            records.holders,
            nodes,
            &masked,
            TreeFacts::default(),
            Vec::new(),
        );
        let mut possible = Vec::new();
        inline_marks(&shadow, &mut possible);
        let candidates: HashSet<_> = possible
            .iter()
            .filter(|d| TextRule::from_code(d.code) == Some(TextRule::UnclosedInlineEmphasis))
            .filter_map(|d| Some(d.pos?.start_offset as usize))
            .collect();
        self.earlier(records, &candidates);
    }

    fn earlier(&mut self, records: &Records<'_>, candidates: &HashSet<usize>) {
        let mut next = [0; 2];
        for (i, line) in records.lines.iter().enumerate().rev() {
            for (offset, b) in line.text.bytes().enumerate().rev() {
                if !matches!(b, b'*' | b'/') {
                    continue;
                }
                let at = line.start + offset;
                let depth = &mut next[usize::from(b == b'/')];
                if !self.writable.contains(&SourceOffset(at)) {
                    *depth = 0;
                    continue;
                }
                match self.marks.entry(SourceOffset(at)) {
                    Entry::Occupied(_) => *depth = 1,
                    Entry::Vacant(slot) if *depth > 0 && candidates.contains(&at) => {
                        *depth += 1;
                        slot.insert(Round(*depth));
                    }
                    Entry::Vacant(_) => *depth = 0,
                }
            }
            if !records.prev_same_leaf(i) {
                next = [0; 2];
            }
        }
    }
}
