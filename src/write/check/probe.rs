//! Probes: trial writes of one escape candidate at a time, and the shapes they
//! try.

use super::super::lost::losses_below;
use super::super::node::{N, children, id, text, ty, written_inlines};
use super::super::state::{ProbeResult, Spelling, Writer};
use super::{
    Bracket, Check, ProbeChains, ProbeKinds, advance_probe_chain, escape_at, exhausted, oust,
    probe_round, texts_below,
};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::grammar;
use crate::write::node::kind;
use std::fmt::Write as _;

pub(super) const MAX_PROBE_ROUNDS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Site {
    Content,
    Across,
}

/// What a probe takes over into the comparison of its round.
pub(super) enum Takes<'t> {
    All,
    Across {
        closer: usize,
        word: usize,
        own: AddrSet<usize>,
        mark: Option<u8>,
        /// The probe reads note content without its sigil, where a caret pair opens a note (C2-I-089).
        note: bool,
    },
    #[allow(dead_code)]
    Never(std::marker::PhantomData<&'t ()>),
}

impl Takes<'_> {
    pub(super) fn takes(&self, node: V<'_>, at: usize) -> bool {
        match self {
            Self::All => true,
            Self::Across {
                closer,
                word,
                own,
                mark,
                note,
            } => {
                id(node) != *closer
                    && id(node) != *word
                    && !(own.contains(&id(node))
                        && mark.is_some_and(|m| text(node).as_bytes().get(at) == Some(&m)))
                    && !(*note
                        && own.contains(&id(node))
                        && in_caret_pair(text(node).as_bytes(), at))
            }
            Self::Never(_) => false,
        }
    }
}

pub(super) fn in_caret_pair(b: &[u8], at: usize) -> bool {
    let pair = |i: usize| {
        b.get(i..i + 2).is_some_and(|pair| {
            pair == grammar::INLINE_NOTE.as_bytes() || pair == grammar::NOTE_REF.as_bytes()
        })
    };
    pair(at) || at.checked_sub(1).is_some_and(pair)
}

pub(super) fn node_state(w: &Writer<'_>, c: &Check<'_>, node: V<'_>) -> Option<String> {
    let escapes = (kind(node) == NodeKind::Text)
        .then(|| w.sp.escapes.get(&id(node)))
        .flatten();
    let marks = (kind(node) == NodeKind::Text)
        .then(|| c.marks.get(&id(node)))
        .flatten();
    let form = w.forms.get(&id(node));
    let keys = w.sp.lost_keys.get(&id(node));
    let lost = w.is_lost(node);
    if escapes.is_none() && marks.is_none() && form.is_none() && keys.is_none() && !lost {
        return None;
    }
    let mut marks: Vec<(usize, bool)> = marks
        .map(|m| m.iter().map(|(a, b)| (*a, *b)).collect())
        .unwrap_or_default();
    marks.sort_unstable();
    Some(format!("{escapes:?}{marks:?}{form:?}{keys:?}{lost}"))
}

pub(super) fn probe_key<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
) -> String {
    let mut key = format!(
        "{}{}|{flags}|{}|{:?}",
        u8::from(site == Site::Across),
        u8::from(w.kind_escapes),
        w.node_id(e),
        node_state(w, c, e)
    );
    for n in expected {
        let nid = w.node_id(n);
        key.push(',');
        key.push_str(&nid.to_string());
    }
    let mut pending: Vec<V<'_>> = expected.to_vec();
    while let Some(n) = pending.pop() {
        if kind(n) == NodeKind::Ruby {
            pending.extend(written_inlines(n));
        } else {
            pending.extend(children(n));
        }
        if let Some(state) = node_state(w, c, n) {
            let nid = w.node_id(n);
            key.push(';');
            key.push_str(&nid.to_string());
            key.push(':');
            key.push_str(&state);
        }
    }
    key
}

pub(super) fn probe_escapes<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
    takes: &Takes<'t>,
) -> Option<bool> {
    let mut order = Vec::new();
    let shape = probe_shape(w, c, e, expected, flags, site, takes, &mut order);
    if let Some((found, taken, asked)) = shape.as_ref().and_then(|k| w.probe_shapes.get(k)).cloned()
    {
        w.note_asked(asked);
        for (place, at) in taken {
            if let Some(&n) = order.get(place) {
                escape_at(w, c, n, at);
            }
        }
        return found;
    }
    let key = probe_key(w, c, e, expected, flags, site);
    if let Some(known) = w.probes.get(&key).cloned() {
        w.note_asked(known.asked);
        for (n, at) in known.taken {
            escape_at(w, c, n, at);
        }
        return known.found;
    }
    let before = c.escapes.len();
    let outer = w.take_asked();
    let found = run_probe(w, c, e, expected, flags, takes);
    let asked = w.take_asked();
    w.note_asked(outer);
    w.note_asked(asked);
    if !exhausted(w) {
        let escapes = c.escapes.get(before..).unwrap_or(&[]).to_vec();
        if let Some(shape) = shape {
            let places: AddrMap<usize, usize> =
                order.iter().enumerate().map(|(p, n)| (id(n), p)).collect();
            let taken: Option<Vec<(usize, usize)>> = escapes
                .iter()
                .map(|&(n, at)| places.get(&id(n)).map(|&p| (p, at)))
                .collect();
            if let Some(taken) = taken {
                w.probe_shapes.insert(shape, (found, taken, asked));
            }
        }
        w.probes.insert(
            key,
            ProbeResult {
                found,
                taken: escapes,
                asked,
            },
        );
    }
    found
}

/// Inline types whose write and comparison read nothing but their own fields and repair state.
pub(super) const SHAPED: &[NodeKind] = &[
    NodeKind::Text,
    NodeKind::SoftBreak,
    NodeKind::Emphasis,
    NodeKind::Strong,
    NodeKind::Underline,
    NodeKind::Highlight,
    NodeKind::Superscript,
    NodeKind::Subscript,
    NodeKind::Insert,
    NodeKind::Delete,
    NodeKind::Strike,
];

/// A probe reads only the inlines it writes: two probes of inlines alike in fields and repair state, and
/// in the place of the node `e` and of what `takes` keeps, give the same escapes at the same places.
/// `None` where a node of another type takes part; `order` the nodes by place.
#[allow(clippy::too_many_arguments)]
pub(super) fn probe_shape<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    site: Site,
    takes: &Takes<'t>,
    order: &mut Vec<N<'t>>,
) -> Option<String> {
    if !SHAPED.contains(&kind(e)) {
        return None;
    }
    let mut key = format!(
        "{}{}{}{}|{flags}|{}|{:?}|{:?}|",
        u8::from(site == Site::Across),
        u8::from(w.kind_escapes),
        u8::from(w.closer_kinds),
        u8::from(w.whole_trials),
        ty(e),
        w.open_above.get(&id(e)),
        node_state(w, c, e),
    );
    for n in expected {
        shape_into(w, c, *n, &mut key, order)?;
    }
    if let Takes::Across {
        closer,
        word,
        own,
        mark,
        note,
    } = takes
    {
        let place = |n: usize| order.iter().position(|o| id(o) == n);
        let mut own: Vec<Option<usize>> = own.iter().map(|&n| place(n)).collect();
        own.sort_unstable();
        let _ = write!(
            key,
            "|{:?}{:?}{own:?}{mark:?}{note}",
            place(*closer),
            place(*word)
        );
    }
    Some(key)
}

pub(super) fn shape_into<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    n: N<'t>,
    key: &mut String,
    order: &mut Vec<N<'t>>,
) -> Option<()> {
    if !SHAPED.contains(&kind(n)) {
        return None;
    }
    order.push(n);
    key.push('(');
    let mut kids = Vec::new();
    let mut plain = true;
    n.each(&mut |field, value| match field {
        "pos" => {}
        "children" => kids.extend(children(n)),
        _ if value.is_container() => plain = false,
        _ => {
            key.push_str(field);
            if let Some(s) = value.as_str() {
                let _ = write!(key, "={}:{s};", s.len());
            } else {
                let _ = write!(key, "={value};");
            }
        }
    });
    if !plain {
        return None;
    }
    if let Some(state) = node_state(w, c, n) {
        key.push_str(&state);
    }
    key.push('|');
    if let Some(open) = w.open_above.get(&id(n)) {
        let _ = write!(key, "{open}");
    }
    if let Some(fact) = w.fact(n) {
        let _ = write!(key, "{fact:?}");
    }
    for k in kids {
        shape_into(w, c, k, key, order)?;
    }
    key.push(')');
    Some(())
}

pub(super) fn probe_spelling<'t>(w: &Writer<'t>, expected: &[N<'t>], e: N<'t>) -> Spelling<'t> {
    let mut escapes = AddrMap::default();
    for n in expected {
        let texts = if kind(n) == NodeKind::Text {
            vec![*n]
        } else {
            texts_below(*n)
        };
        for t in texts {
            if let Some(own) = w.sp.escapes.get(&id(t)) {
                escapes.insert(id(t), own.clone());
            }
        }
    }
    let (lost, lost_keys) = losses_below(w, expected, Some(e));
    Spelling {
        escapes,
        attempts: AddrMap::default(),
        losses: Vec::new(),
        lost,
        lost_keys,
    }
}

pub(super) fn run_probe<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    expected: &[N<'t>],
    flags: u32,
    takes: &Takes<'t>,
) -> Option<bool> {
    let mut probe = probe_spelling(w, expected, e);
    let mut found = false;
    let mut chains = ProbeChains::default();
    let mut chain_eligible = None;
    let mut kinds = ProbeKinds {
        blocks: None,
        partners: None,
    };
    let mut round = 0;
    while round < MAX_PROBE_ROUNDS {
        if exhausted(w) {
            return Some(found);
        }
        std::mem::swap(&mut w.sp, &mut probe);
        let result = probe_round(w, e, expected, flags, &mut kinds);
        std::mem::swap(&mut w.sp, &mut probe);
        let Some((asked, lossy, ousted, pure)) = result else {
            return if round == 0 { None } else { Some(found) };
        };
        let placed: Vec<(N<'t>, usize)> = asked
            .into_iter()
            .filter(|&(n, at)| takes.takes(n, at) && escape_at(w, c, n, at))
            .collect();
        if placed.is_empty() && lossy {
            return if round == 0 { None } else { Some(found) };
        }
        if placed.is_empty() {
            return Some(found);
        }
        found = true;
        add_round_probe_escapes(&mut probe, &placed);
        if !ousted.is_empty() {
            oust(w, c, &mut probe, &ousted, (e, expected, flags), &mut kinds);
        }
        if let Some(only) = chain_probe_step(pure, &ousted, &placed, expected, &mut chain_eligible)
        {
            round += advance_probe_chain(
                w,
                c,
                &mut probe,
                e,
                expected,
                flags,
                takes,
                &mut chains,
                only,
                MAX_PROBE_ROUNDS - round - 1,
            );
        } else {
            chains = ProbeChains::default();
        }
        round += 1;
    }
    Some(found)
}

pub(super) fn chain_probe_step<'t>(
    pure: bool,
    ousted: &[Bracket<'t>],
    placed: &[Bracket<'t>],
    expected: &[N<'t>],
    eligible: &mut Option<bool>,
) -> Option<Bracket<'t>> {
    if pure
        && ousted.is_empty()
        && placed.len() == 1
        && *eligible.get_or_insert_with(|| {
            expected
                .iter()
                .all(|&n| matches!(kind(n), NodeKind::Text | NodeKind::Code))
        })
    {
        placed.first().copied()
    } else {
        None
    }
}

/// One sort per node and round, so several escapes on one node stay linear.
pub(super) fn add_round_probe_escapes(probe: &mut Spelling<'_>, placed: &[(N<'_>, usize)]) {
    if let [(node, at)] = placed {
        let list = probe.escapes.entry(id(*node)).or_default();
        list.push(*at);
        #[cfg(test)]
        super::super::PROBE_SORTED.with(|c| c.set(c.get() + list.len()));
        list.sort_unstable();
        return;
    }
    let mut touched: AddrSet<usize> = AddrSet::default();
    for &(n, at) in placed {
        probe.escapes.entry(id(n)).or_default().push(at);
        touched.insert(id(n));
    }
    for n in touched {
        if let Some(list) = probe.escapes.get_mut(&n) {
            #[cfg(test)]
            super::super::PROBE_SORTED.with(|c| c.set(c.get() + list.len()));
            list.sort_unstable();
        }
    }
}
