//! Probe chains: openers before a candidate, batched bracket probes and probe
//! rounds.

use super::super::inline::write_inlines;
use super::super::kinds::KindBlocks;
use super::super::node::{N, children, id, text};
use super::super::state::{Spelling, Writer};
use super::{
    Check, Chunk, Partners, Takes, compare_inlines, escape_at, escape_partner_closers,
    extend_chains, mark, partner_closers,
};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{byte, ch};
use crate::write::node::kind;
use std::collections::HashSet;

/// C2-W-125: the escapes in `ousted` come out of the probe and of `c` where the probed inlines read
/// back without them, the brace of case one alone giving the tree.
pub(super) fn oust<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    ousted: &[(N<'t>, usize)],
    (e, expected, flags): (N<'t>, &[N<'t>], u32),
    kinds: &mut ProbeKinds<'t>,
) {
    std::mem::swap(&mut w.sp, probe);
    let base = probe_round(w, e, expected, flags, kinds);
    std::mem::swap(&mut w.sp, probe);
    let Some((_, base_lossy, _, _)) = base else {
        return;
    };
    let placed = probe.escapes.clone();
    for &(n, at) in ousted {
        if let Some(list) = probe.escapes.get_mut(&id(n)) {
            list.retain(|&x| x != at);
        }
    }
    std::mem::swap(&mut w.sp, probe);
    let result = probe_round(w, e, expected, flags, kinds);
    std::mem::swap(&mut w.sp, probe);
    if !result.is_some_and(|(asked, lossy, _, _)| asked.is_empty() && (!lossy || base_lossy)) {
        probe.escapes = placed;
        return;
    }
    for &(n, at) in ousted {
        if !c.drop_escape(id(n), at) && w.escapes_of(n).contains(&at) {
            c.retracted.push((n, at));
        }
        mark(c, n, at, false);
    }
}

/// The kind blocks and bracket partners of the probed inlines, kept across the rounds of one probe.
pub(super) struct ProbeKinds<'t> {
    pub(super) blocks: Option<KindBlocks<'t>>,
    pub(super) partners: Option<Partners<'t>>,
}

pub(super) type Bracket<'t> = (N<'t>, usize);

#[derive(Default)]
pub(super) struct ProbeChains<'t> {
    backward: Vec<Bracket<'t>>,
    forward: Vec<Bracket<'t>>,
}

/// Text openers that a freed closer could reach, nearest first.
pub(super) fn openers_before<'t>(
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    only: Bracket<'t>,
) -> Vec<Bracket<'t>> {
    let Some(index) = expected.iter().position(|n| id(*n) == id(only.0)) else {
        return Vec::new();
    };
    let mut openers = Vec::new();
    let mut depth = 0;
    for &node in expected.iter().take(index + 1).rev() {
        if kind(node) != NodeKind::Text {
            continue;
        }
        let bytes = text(node).as_bytes();
        let end = if id(node) == id(only.0) {
            only.1
        } else {
            bytes.len()
        };
        let mut escaped = probe
            .escapes
            .get(&id(node))
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .rev()
            .peekable();
        for at in (0..end).rev() {
            while escaped.peek().is_some_and(|&&skip| skip > at) {
                escaped.next();
            }
            if escaped.peek().is_some_and(|&&skip| skip == at) {
                escaped.next();
                continue;
            }
            match bytes.get(at) {
                Some(&byte::RBRACKET) => depth += 1,
                Some(&byte::LBRACKET) if depth > 0 => depth -= 1,
                Some(&byte::LBRACKET) => openers.push((node, at)),
                _ => {}
            }
        }
    }
    openers
}

/// The group's unmatched text brackets before one just escaped, in source order reversed.
pub(super) fn forward_probe_openers<'t>(
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    only: Bracket<'t>,
) -> Vec<Bracket<'t>> {
    let Some(index) = expected.iter().position(|n| id(*n) == id(only.0)) else {
        return Vec::new();
    };
    if text(only.0) != "[" {
        return Vec::new();
    }
    let mut openers = Vec::new();
    for &node in expected.iter().skip(index + 1) {
        if kind(node) == NodeKind::Code {
            continue;
        }
        if kind(node) != NodeKind::Text || text(node) != "[" {
            break;
        }
        if !probe.escapes.get(&id(node)).is_some_and(|a| a.contains(&0)) {
            openers.push((node, 0));
        }
    }
    openers
}

#[allow(clippy::too_many_arguments)]
pub(super) fn advance_probe_chain<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    chains: &mut ProbeChains<'t>,
    only: Bracket<'t>,
    remaining: usize,
) -> usize {
    if text(only.0).as_bytes().get(only.1) != Some(&byte::LBRACKET) {
        *chains = ProbeChains::default();
        return 0;
    }
    let backward = chains
        .backward
        .first()
        .is_some_and(|&b| same_bracket(b, only));
    let forward = chains
        .forward
        .first()
        .is_some_and(|&b| same_bracket(b, only));
    if backward || forward {
        let candidates = if backward {
            openers_before(probe, expected, only)
        } else {
            forward_probe_openers(probe, expected, only)
        };
        let skipped = batch_probe_brackets(
            w,
            c,
            probe,
            e,
            expected,
            flags,
            takes,
            &candidates,
            remaining,
        );
        if skipped > 0 {
            *chains = ProbeChains::default();
            return skipped;
        }
    }
    *chains = ProbeChains {
        backward: openers_before(probe, expected, only),
        forward: forward_probe_openers(probe, expected, only),
    };
    0
}

pub(super) fn same_bracket(a: Bracket<'_>, b: Bracket<'_>) -> bool {
    id(a.0) == id(b.0) && a.1 == b.1
}

#[allow(clippy::too_many_arguments)]
pub(super) fn batch_probe_brackets<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    probe: &mut Spelling<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    candidates: &[Bracket<'t>],
    remaining: usize,
) -> usize {
    if remaining < 3 || !c.trials.is_empty() {
        return 0;
    }
    let mut size = (remaining - 1).min(candidates.len().saturating_sub(1));
    while size >= 2 {
        if batch_candidates_taken(takes, candidates, size)
            && let Some((mut trial, charged)) =
                trial_probe_batch(w, c, probe, expected, flags, candidates, size)
            && w.work_chars.saturating_add(charged) <= w.work_limit.min(w.work_cap)
            && candidates.get(size).is_some_and(|&target| {
                verify_probe_batch(&mut trial, e, expected, flags, takes, target)
            })
        {
            for &(node, at) in candidates.iter().take(size + 1) {
                escape_at(w, c, node, at);
                add_probe_escape(probe, node, at);
            }
            w.parses += size + 1;
            w.work_chars = w.work_chars.saturating_add(charged);
            return size + 1;
        }
        size >>= 1;
    }
    0
}

pub(super) fn batch_candidates_taken(
    takes: &Takes<'_>,
    candidates: &[Bracket<'_>],
    size: usize,
) -> bool {
    candidates
        .iter()
        .take(size + 1)
        .all(|&(node, at)| takes.takes(node, at))
}

pub(super) fn verify_probe_batch<'t>(
    trial: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
    target: Bracket<'t>,
) -> bool {
    let mut kinds = ProbeKinds {
        blocks: None,
        partners: None,
    };
    let Some((asked, lossy, ousted, pure)) = probe_round(trial, e, expected, flags, &mut kinds)
    else {
        return false;
    };
    pure && !lossy
        && ousted.is_empty()
        && asked.len() == 1
        && asked
            .first()
            .is_some_and(|&escape| same_bracket(escape, target))
        && takes.takes(target.0, target.1)
}

pub(super) fn trial_probe_batch<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    probe: &Spelling<'t>,
    expected: &[N<'t>],
    flags: u32,
    candidates: &[Bracket<'t>],
    size: usize,
) -> Option<(Writer<'t>, usize)> {
    let mut trial = isolated_probe_writer(w, probe);
    let unit = candidates
        .iter()
        .take(size)
        .all(|&(node, at)| text(node) == "[" && at == 0);
    let first = format!("{}\n", write_inlines(&mut trial, expected, flags));
    if unit {
        for &(node, at) in candidates.iter().take(size) {
            if !trial_escape(w, c, &mut trial.sp, node, at) {
                return None;
            }
        }
        let final_len = write_inlines(&mut trial, expected, flags).len() + 1;
        if final_len == first.len() + size {
            return Some((trial, (size + 1) * first.len() + size * (size + 1) / 2));
        }
        return None;
    }
    let mut charged = first.len();
    for &(node, at) in candidates.iter().take(size) {
        if !trial_escape(w, c, &mut trial.sp, node, at) {
            return None;
        }
        charged += write_inlines(&mut trial, expected, flags).len() + 1;
    }
    Some((trial, charged))
}

pub(super) fn trial_escape<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    probe: &mut Spelling<'t>,
    node: N<'t>,
    at: usize,
) -> bool {
    if c.marks.get(&id(node)).and_then(|m| m.get(&at)) == Some(&false)
        || w.escapes_of(node).contains(&at)
        || probe
            .escapes
            .get(&id(node))
            .is_some_and(|a| a.contains(&at))
    {
        return false;
    }
    add_probe_escape(probe, node, at);
    true
}

pub(super) fn add_probe_escape(probe: &mut Spelling<'_>, node: N<'_>, at: usize) {
    let list = probe.escapes.entry(id(node)).or_default();
    list.push(at);
    list.sort_unstable();
}

/// A batch trial gets the fixed options and no mutable readback stores of the real writer.
pub(super) fn isolated_probe_writer<'t>(w: &Writer<'t>, probe: &Spelling<'t>) -> Writer<'t> {
    let mut trial = Writer::new(w.pool, w.align_tables);
    trial.div_matchers.clone_from(&w.div_matchers);
    trial.named_divs.clone_from(&w.named_divs);
    trial.extensions.clone_from(&w.extensions);
    trial.sp = probe.clone();
    trial.forms.clone_from(&w.forms);
    trial.round_forms.clone_from(&w.round_forms);
    trial.glued.clone_from(&w.glued);
    trial.braced_anyway.clone_from(&w.braced_anyway);
    trial.pair_forms.braces.clone_from(&w.pair_forms.braces);
    trial.facts.clone_from(&w.facts);
    trial.wrap_points.clone_from(&w.wrap_points);
    trial.wrap_starts.clone_from(&w.wrap_starts);
    trial.abbreviations.clone_from(&w.abbreviations);
    trial.link_keys = w.link_keys.clone();
    trial.core_sources.clone_from(&w.core_sources);
    trial.sources.closed.clone_from(&w.sources.closed);
    trial.sources.refused.clone_from(&w.sources.refused);
    trial.sources.held_breaks.clone_from(&w.sources.held_breaks);
    trial.kind_escapes = w.kind_escapes;
    trial.closer_kinds = w.closer_kinds;
    trial.whole_trials = w.whole_trials;
    trial.no_mark_text = w.no_mark_text;
    trial.open_above.clone_from(&w.open_above);
    trial.raw_refs.clone_from(&w.raw_refs);
    trial.tree_refs = w.tree_refs;
    trial.tree_ref_ids.clone_from(&w.tree_ref_ids);
    trial.strict_pairs = w.strict_pairs;
    trial.stand_ins.clone_from(&w.stand_ins);
    trial.collapsed_reads.clone_from(&w.collapsed_reads);
    trial
        .collapsed_candidates
        .by_key
        .clone_from(&w.collapsed_candidates.by_key);
    trial
}

/// What one probe round asks for: its escapes, whether it found losses, and the escapes a brace ousts.
pub(super) type ProbeRound<'t> = (Vec<(N<'t>, usize)>, bool, Vec<(N<'t>, usize)>, bool);

/// C2-I-118: counts, once per group, the inline constructs around the content of each inline node of `group`.
/// A probe writes that content apart, and read from the top it would nest past the cap the document reads it at:
/// every deeper level then differs, and the probes of those levels repeat the whole content once per level.
pub fn count_open_above<'t>(w: &mut Writer<'t>, group: Arr<'t>) {
    let key = group.first().map(|n| (id(n), group.len()));
    if key.is_none() || w.open_above_of == key {
        return;
    }
    w.open_above_of = key;
    w.open_above.clear();
    let mut pending: Vec<(N<'t>, Option<usize>)> = group.iter().map(|n| (n, None)).collect();
    while let Some((n, above)) = pending.pop() {
        let own = above.or_else(|| super::super::node::is_inline_parent(n).then_some(0));
        if let Some(open) = own.filter(|&open| open > 0) {
            w.open_above.insert(id(n), open);
        }
        super::super::node::for_each_slot(n, false, &mut |kids, _, _| {
            pending.extend(kids.iter().map(|k| (k, own.map(|open| open + 1))));
        });
    }
}

/// One round of a probe, in the spelling of the probe: the escapes it asked for, whether it found losses,
/// and the escapes a brace of case one may take out.
pub(super) fn probe_round<'t>(
    w: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    kinds: &mut ProbeKinds<'t>,
) -> Option<ProbeRound<'t>> {
    // A probe respells in its own spelling, which the journal of the round does not cover.
    let journal = w.attempts_journal.take();
    let result = probe_round_in(w, e, expected, flags, kinds);
    w.attempts_journal = journal;
    result
}

pub(super) fn probe_round_in<'t>(
    w: &mut Writer<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    kinds: &mut ProbeKinds<'t>,
) -> Option<ProbeRound<'t>> {
    let open_above = w.open_above.get(&id(e)).copied().unwrap_or(0);
    let chunk = Chunk::nested(
        format!("{}\n", write_inlines(w, expected, flags)),
        open_above,
    );
    let parsed = chunk.parse(w);
    let block = children(parsed).single()?;
    if kind(block) != NodeKind::Paragraph {
        return None;
    }
    let mut probe = Check {
        flags,
        source: Some(chunk.text().into()),
        identity_v1: w.identity_v1.then_some(()),
        ..Check::default()
    };
    compare_inlines(w, &mut probe, expected, children(block), e);
    if w.kind_escapes {
        escape_probe_kinds(w, &mut probe, expected, &mut kinds.blocks);
        // Every bracketed node writes a `]`: without one there is no partner to escape.
        if chunk.text().contains(ch::RBRACKET) {
            let partners = kinds
                .partners
                .get_or_insert_with(|| partner_closers(expected));
            escape_partner_closers(w, &mut probe, partners);
        }
    }
    extend_chains(w, &mut probe);
    let pure = probe.escapes.len() == 1
        && probe.constructs.len() == 1
        && probe.forms.is_empty()
        && probe.retracted.is_empty()
        && probe.trials.is_empty()
        && probe.losses.is_empty()
        && !probe.misaligned;
    Some((probe.escapes, !probe.losses.is_empty(), probe.ousted, pure))
}

/// C2-W-088: a probe round escapes every opener of each kind its parse reports
/// in the probed inlines, read as one leaf block, as a round of the group does.
/// A C2-W-125 trial or closer repair gives no kind (CC-1568).
pub(super) fn escape_probe_kinds<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    expected: &[N<'t>],
    blocks: &mut Option<KindBlocks<'t>>,
) {
    let trials: HashSet<(usize, usize)> = c.trials.iter().map(|&(n, at)| (id(n), at)).collect();
    let reported: Vec<(N<'t>, usize)> = c
        .escapes
        .iter()
        .filter(|&&(n, at)| {
            !c.closers.contains(&(id(n), at))
                && !c.own_escapes.contains(&(id(n), at))
                && !trials.contains(&(id(n), at))
        })
        .copied()
        .collect();
    if reported.is_empty() {
        return;
    }
    let blocks = blocks.get_or_insert_with(|| KindBlocks::content(expected));
    let mut done = HashSet::new();
    for (n, at) in reported {
        let line = c.line_escapes.contains(&(id(n), at));
        let Some(key) = blocks.key(n, at, line) else {
            continue;
        };
        if done.insert(key.clone()) {
            for (m, offset) in blocks.openers(0, &key) {
                escape_at(w, c, m, offset);
            }
        }
    }
}
