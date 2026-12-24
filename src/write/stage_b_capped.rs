//! C2-I-118 in the kind rescue of C2-W-088: rounds that walk a bracket run past the depth cap, taken several at once.
//!
//! Past the cap the reader pushes no more openers, so a construct opens on the last bracket it pushed. Each round
//! escapes that opener and the next round reads the same construct one bracket later, a full parse per bracket
//! (carve-rs#5816). `Skip` places the escapes of many such rounds at once and keeps a jump only where the parse
//! behind it asks for what the skipped rounds would have asked next, so the escapes are the ones the rounds place.
//!
//! Below the cap a nest of literal brackets walks the same way where each escape lets the next bracket of the nest
//! open or close in turn, often a `[` and a `]` by turns (carve-rs#6229). Such rounds repeat with a short period.
//! Rounds that repair the missing node a literal brace ran into take the braces of its content from the last to the
//! first (carve#8675), and rounds that repair one level of a nest each go on at the same place of the next level
//! (carve-rs#6214). A walk from node to node may ask for one character at a time at uneven distances (carve#8683).

use super::super::check::Check;
use super::super::node::{N, id, text};
use super::super::state::Writer;
use super::super::{Round, SavedGroup, blocks, compare_group, reset_lines};
use super::may_parse;
use super::rescues::add_requested;
use super::scan::MAX_ROUNDS;
use super::stride::StrideWalk;
use super::walk::{BraceWalk, History, Stream};
use crate::tables::INLINE_DEPTH;
use crate::view::Arr;
use crate::write::grammar::byte;
use std::collections::HashSet;

/// The brackets the coming rounds ask for. Round `k` takes the next bracket of each stream of phase `k % phases`.
struct Runs<'t> {
    phases: Vec<Vec<Stream<'t>>>,
    /// Predicted from earlier rounds, so the round before a read-back must ask as predicted too.
    predicted: bool,
    /// The rounds a jump may take.
    longest: usize,
    /// The rounds the first trial takes.
    step: usize,
}

/// A walk whose end the texts do not show, so a jump grows from a short first trial.
const FIRST_STEP: usize = 2;

/// The fewest rounds a jump saves a parse with.
const LEAST_JUMP: usize = 2;

impl<'t> Runs<'t> {
    /// The runs behind the escapes `failed` asks for, where all it asks is the escape of capped openers.
    fn of(w: &Writer<'t>, failed: &Check<'t>) -> Option<Self> {
        let capped = |node: N<'t>, at: usize| {
            failed
                .capped
                .iter()
                .any(|(e, opener, _)| id(*e) == id(node) && *opener == at)
        };
        if failed.escapes.is_empty()
            || !failed.forms.is_empty()
            || !failed.retracted.is_empty()
            || !failed.escapes.iter().all(|(node, at)| capped(*node, *at))
        {
            return None;
        }
        let runs = failed
            .escapes
            .iter()
            .map(|&(node, opener)| {
                let recorded = failed
                    .capped
                    .iter()
                    .find(|(e, at, _)| id(*e) == id(node) && *at == opener)
                    .map_or(0, |(_, _, stop)| *stop);
                // A run ends at the next opener the round asks for in its text, so no two runs share an escape.
                let stop = failed
                    .escapes
                    .iter()
                    .filter(|(e, at)| id(*e) == id(node) && *at > opener)
                    .map(|(_, at)| *at)
                    .fold(recorded, usize::min);
                let value = text(node).as_bytes();
                let held = w.escapes_of(node);
                let behind = (opener + 1..stop.min(value.len())).filter(|&at| {
                    value.get(at) == Some(&byte::LBRACKET) && held.binary_search(&at).is_err()
                });
                std::iter::once(opener)
                    .chain(behind)
                    .map(|at| (node, at))
                    .collect()
            })
            .collect();
        Some(Self::of_brackets(vec![runs], false))
    }

    /// A jump over brackets stops before the first round that has none left, or that takes a predicted walk to the
    /// depth cap.
    fn of_brackets(phases: Vec<Vec<Stream<'t>>>, predicted: bool) -> Self {
        let period = phases.len();
        let ends = phases.iter().enumerate().map(|(phase, streams)| {
            phase + period * streams.iter().map(Vec::len).max().unwrap_or(0)
        });
        let caps = phases
            .iter()
            .flatten()
            .filter(|_| predicted)
            .filter_map(|stream| Some(period * rounds_to_cap(stream)?));
        let longest = ends.chain(caps).min().unwrap_or(0);
        Self {
            phases,
            predicted,
            longest,
            step: FIRST_STEP,
        }
    }

    /// No round is behind the shortest stream, whose end its texts need not show.
    fn of_strides(streams: Vec<Stream<'t>>) -> Self {
        let longest = streams.iter().map(Vec::len).min().unwrap_or(0);
        Self {
            phases: vec![streams],
            predicted: true,
            longest,
            step: FIRST_STEP,
        }
    }

    /// The streams of a brace walk are of one length. A jump leaves the last round out, which the parse behind the
    /// jump then has to ask for.
    fn of_braces(streams: Vec<Stream<'t>>) -> Self {
        let longest = streams.first().map_or(0, |s| s.len().saturating_sub(1));
        Self {
            phases: vec![streams],
            predicted: true,
            longest,
            step: longest,
        }
    }

    /// The escapes round `k` asks for.
    fn round(&self, k: usize) -> impl Iterator<Item = (N<'t>, usize)> + '_ {
        let period = self.phases.len();
        self.phases
            .get(k % period)
            .into_iter()
            .flatten()
            .filter_map(move |stream| stream.get(k / period).copied())
    }

    /// Moves the placed escapes from those of rounds `..from` to those of rounds `..to`.
    fn place(&self, w: &mut Writer<'t>, from: usize, to: usize) {
        for k in to.min(from)..to.max(from) {
            for (node, at) in self.round(k) {
                if to > from {
                    w.add_escape(node, at);
                } else if let Some(offsets) = w.sp.escapes.get_mut(&id(node))
                    && let Ok(place) = offsets.binary_search(&at)
                {
                    offsets.remove(place);
                }
            }
        }
    }

    /// Whether the parse `failed` asks for exactly the escapes of round `k`, and adding what it asks adds nothing else.
    fn asks_round(
        &self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        failed: &Check<'t>,
        round: &Round<'_>,
        k: usize,
    ) -> bool {
        let wanted: HashSet<_> = self.round(k).map(|(node, at)| (id(node), at)).collect();
        let asked: Vec<_> = failed
            .escapes
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        if wanted.is_empty()
            || asked.len() != wanted.len()
            || !asked.iter().all(|e| wanted.contains(e))
            || !failed.forms.is_empty()
            || !failed.retracted.is_empty()
        {
            return false;
        }
        let saved = SavedGroup::new(w, group);
        let before = placed_escapes(w, group);
        let _ = add_requested(w, group, failed, round.last);
        let exact = placed_escapes(w, group) == before + wanted.len();
        saved.restore(w, w.sp.losses.len(), group);
        exact
    }
}

/// C2-I-118: a nest of more `[` than the reader pushes may read back only where its bare ones come down to the cap.
/// The brackets of `stream` a jump may take before that place, which is left to the rounds; `None` below it.
fn rounds_to_cap(run: &Stream<'_>) -> Option<usize> {
    /// Room for the brackets of the nodes around the nest, which take entries too.
    const MARGIN: usize = 4;
    let opens = run
        .first()
        .is_some_and(|&(node, at)| text(node).as_bytes().get(at) == Some(&byte::LBRACKET));
    (opens && run.len() + MARGIN >= INLINE_DEPTH)
        .then(|| run.len().saturating_sub(INLINE_DEPTH + MARGIN))
}

fn placed_escapes(w: &Writer<'_>, group: Arr<'_>) -> usize {
    let mut ids = Vec::new();
    for node in group {
        super::super::repair::node_ids(node, &mut ids);
    }
    ids.iter()
        .filter_map(|n| w.sp.escapes.get(n))
        .map(Vec::len)
        .sum()
}

pub(super) enum Ahead {
    /// The group reads back with the escapes the rounds stop at.
    Kept,
    /// The escapes of this many rounds are placed, the last one verified; the rounds go on from there.
    Moved(usize),
    /// Nothing changed; the round adds what it asks as usual.
    Stayed,
    /// A trial ran out of the repair budget, which refused the group.
    Refused,
}

/// The jump state of one kind rescue. After a jump that did not hold, the next attempts wait twice as many rounds,
/// so a run the rounds do not walk costs a bounded share of extra parses.
pub(super) struct Skip<'t> {
    on: bool,
    history: History<'t>,
    braces: BraceWalk<'t>,
    strides: StrideWalk<'t>,
    /// The last jump met the end of its walk, so the next round takes no walk from the rounds it took.
    ended: bool,
    wait: usize,
    backoff: usize,
}

impl<'t> Skip<'t> {
    /// `on` where the group holds enough `[` for the reader to reach its depth cap.
    pub(super) fn new(on: bool) -> Self {
        Self {
            on,
            history: History::default(),
            braces: BraceWalk::default(),
            strides: StrideWalk::default(),
            ended: false,
            wait: 0,
            backoff: 1,
        }
    }

    /// Takes several rounds at once, where the round `failed` asks only for capped openers or for the next brackets
    /// of a walk the rounds before it started.
    pub(super) fn ahead(
        &mut self,
        w: &mut Writer<'t>,
        at: (N<'t>, Arr<'t>, bool),
        round: &mut Round<'_>,
        failed: &Check<'t>,
    ) -> Ahead {
        let runs = self.runs(w, at.1, round, failed);
        self.history.push(failed);
        self.braces.push(failed);
        self.strides.push(at.1, failed);
        let Some(runs) = runs else {
            return Ahead::Stayed;
        };
        let ahead = self.jump(w, at, round, &runs);
        if let Ahead::Moved(taken) = ahead {
            self.history = History::default();
            self.braces = BraceWalk::default();
            // The round `failed` itself was the first one taken.
            for k in taken.saturating_sub(MAX_ROUNDS).max(1)..taken {
                self.strides.push_taken(runs.round(k));
            }
        }
        ahead
    }

    fn runs(
        &mut self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        round: &Round<'_>,
        failed: &Check<'t>,
    ) -> Option<Runs<'t>> {
        if self.on && self.wait == 0 {
            let capped = Runs::of(w, failed);
            if capped.is_some() {
                return capped;
            }
        }
        let walk = self.walk(w, group, failed)?;
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        walk.asks_round(w, group, failed, round, 0).then_some(walk)
    }

    /// The walk the round `failed` goes on with.
    fn walk(&mut self, w: &Writer<'t>, group: Arr<'t>, failed: &Check<'t>) -> Option<Runs<'t>> {
        if self.braces.goes_on(failed) {
            let braces = Runs::of_braces(if self.wait == 0 {
                BraceWalk::streams(w, failed)
            } else {
                Vec::new()
            });
            // The walk may go on in another node where this one has no brace left.
            if self.wait > 0 || braces.longest >= LEAST_JUMP {
                return Some(braces);
            }
        }
        if let Some(phases) = self.history.walk(w, failed) {
            return Some(Runs::of_brackets(phases, true));
        }
        if std::mem::take(&mut self.ended) {
            return None;
        }
        let turns = self.strides.turns(w, group, failed);
        if let Some(turns) = turns.map(|turns| Runs::of_brackets(turns, true))
            && turns.longest >= LEAST_JUMP
        {
            return Some(turns);
        }
        let strides = self.strides.streams(w, group, failed)?;
        Some(Runs::of_strides(strides))
    }

    fn jump(
        &mut self,
        w: &mut Writer<'t>,
        (doc, group, first): (N<'t>, Arr<'t>, bool),
        round: &mut Round<'_>,
        runs: &Runs<'t>,
    ) -> Ahead {
        let (last, source) = (round.last, round.source);
        let at = (doc, group, first);
        // Rounds `..good` are placed and the parse with them asks for round `good`, as the rounds would.
        let mut good = 0;
        let mut step = runs.step;
        // The comparison of a rejected trial counts attempts too, and the next rounds repair by them.
        let state = |w: &Writer<'t>| runs.predicted.then(|| SavedGroup::new(w, group));
        let mut kept = state(w);
        let longest = runs.longest;
        loop {
            let to = (good + step).min(longest);
            if to < good + LEAST_JUMP {
                break;
            }
            runs.place(w, good, to);
            let Some(parsed) = trial(w, at, round) else {
                return Ahead::Refused;
            };
            if round.equal {
                match settle(w, at, round, runs, good, to) {
                    Ahead::Stayed if runs.predicted => {}
                    Ahead::Stayed => break,
                    settled => return settled,
                }
            }
            if runs.asks_round(w, group, &parsed, round, to) {
                good = to;
                kept = state(w);
                step *= 2;
                continue;
            }
            if let Some(kept) = &kept {
                kept.clone().restore(w, w.sp.losses.len(), group);
            } else {
                runs.place(w, to, good);
            }
            step = (to - good) / 2;
        }
        if good == 0 {
            (round.last, round.source) = (last, source);
            self.wait = self.backoff;
            self.backoff *= 2;
            return Ahead::Stayed;
        }
        // The parse with rounds `..good` asks for round `good` and nothing else.
        runs.place(w, good, good + 1);
        self.backoff = 1;
        self.ended = good < longest;
        Ahead::Moved(good + 1)
    }
}

/// Keeps the first round count in `good + 1..=to` that reads back, where `to` does, once a trial with it has read
/// back. Where none does after all, the escapes go back to rounds `..good`.
fn settle<'t>(
    w: &mut Writer<'t>,
    at: (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
    runs: &Runs<'t>,
    good: usize,
    to: usize,
) -> Ahead {
    let Some(mut keep) = first_read_back(w, at, round, runs, good, to) else {
        return Ahead::Refused;
    };
    // The search took whole periods; a round inside the last one may read back before it.
    while runs.predicted && keep > good + 1 {
        runs.place(w, to, keep - 1);
        let Some(before) = trial(w, at, round) else {
            return Ahead::Refused;
        };
        let equal = round.equal;
        let asked = equal || runs.asks_round(w, at.1, &before, round, keep - 1);
        runs.place(w, keep - 1, to);
        if !asked {
            return Ahead::Stayed;
        }
        if !equal {
            break;
        }
        keep -= 1;
    }
    for count in [keep, to] {
        runs.place(w, to, count);
        if trial(w, at, round).is_none() {
            return Ahead::Refused;
        }
        if round.equal {
            return Ahead::Kept;
        }
        runs.place(w, count, to);
    }
    runs.place(w, to, good);
    Ahead::Stayed
}

/// Writes the group with the placed escapes and compares its parse; `None` where it may not be parsed. Whether it
/// reads back is `round.equal`.
fn trial<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
) -> Option<Check<'t>> {
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        round.equal = false;
        return None;
    }
    round.rescue = true;
    let parsed = compare_group(w, doc, group, first, round);
    round.rescue = false;
    Some(parsed)
}

/// The first round count in `good + 1..=to` with which the group reads back, where `to` does and `good` does not;
/// the escapes of rounds `..to` are placed on entry and on return. `None` where a trial ran out of the budget.
fn first_read_back<'t>(
    w: &mut Writer<'t>,
    at: (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
    runs: &Runs<'t>,
    good: usize,
    to: usize,
) -> Option<usize> {
    // A walk by turns reads back only behind whole periods, so the search takes the counts that many rounds apart.
    let period = runs.phases.len();
    let least = to - (to - good - 1) / period * period;
    let (mut low, mut high, mut placed) = (0, (to - least) / period, to);
    while low < high {
        let middle = low + (high - low) / 2;
        let count = least + middle * period;
        runs.place(w, placed, count);
        placed = count;
        trial(w, at, round)?;
        if round.equal {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    runs.place(w, placed, to);
    Some(least + high * period)
}
