//! The written emphasis and strong of a group, and their match with those of a parse.

use super::node::{children, for_each_slot, id, kind, span, trees_equal};
use super::pair_places::{Places, Signs};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::grammar::ch;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The emphasis and strong whose form a parse of their group decides.
#[derive(Clone, Default)]
pub(super) struct PairForms<'t> {
    /// Whether the pair is braced, for each that does not take the form of C2-W-069.
    pub(super) braces: AddrMap<usize, bool>,
    /// The last write of each pair of the group that holds its own mark, and with `signs` of every pair.
    written: AddrMap<usize, Pair>,
    /// The pairs written so far that stand in no written pair yet.
    open: Vec<Inner>,
    /// The signs that a trial writes into the pairs to find them in the source.
    pub(super) signs: Option<Signs<'t>>,
    /// Whether this is a fallback write, which counts only without a loss. The first write has tried the forms for that.
    pub(super) is_fallback: bool,
    /// The losses of the groups before.
    reported: usize,
    /// The characters that the last write of the group parsed itself.
    pub(super) write_work: usize,
    /// The characters that the trials of the document parsed.
    pub(super) work: usize,
}

/// A written pair as the one around it counts it.
#[derive(Clone, Copy)]
struct Inner {
    id: usize,
    mark: char,
    /// How many pairs it is, with those it holds.
    count: usize,
}

/// How a pair was written.
#[derive(Clone, Copy)]
pub(super) struct Pair {
    /// `None` where the group had no loss yet.
    outline: Option<u64>,
    /// How many pairs it holds.
    inner: usize,
    is_braced: bool,
    holds_mark: bool,
}

impl Pair {
    /// The length of each of its delimiters.
    pub(super) fn delimiter(&self) -> usize {
        1 + usize::from(self.is_braced)
    }
}

/// How much of a pair the parse holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Held {
    Nothing,
    /// A pair of the parse starts at its opener.
    Opener,
    /// The pair from its opener to its closer, with no pair in it that the tree lacks.
    Whole,
    /// The whole pair with the attributes of the tree.
    WithAttrs,
}

/// How a pair reads back.
#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub(super) held: Held,
    /// Whether it and every pair that looks the same are whole. Such pairs take their form together.
    pub(super) is_like_whole: bool,
    pub(super) is_braced: bool,
    /// Whether the pair holds its own mark, so that its form can be at fault.
    pub(super) holds_mark: bool,
}

impl Fit {
    pub(super) fn is_whole(self) -> bool {
        self.held >= Held::Whole
    }
}

impl PairForms<'_> {
    /// Forgets the earlier groups, whose losses end at `reported`.
    pub(super) fn start_group(&mut self, reported: usize) {
        self.reported = reported;
        if !self.open.is_empty() {
            self.take_written();
        }
        if !self.braces.is_empty() {
            self.braces.clear();
        }
    }

    /// Where the pairs begin that a pair about to be written holds.
    pub(super) fn mark(&self) -> usize {
        self.open.len()
    }

    pub(super) fn sign(&self, pair: usize) -> Option<char> {
        self.signs.as_ref()?.sign(pair)
    }

    /// `text` as a write without signs gives it.
    pub(super) fn unsigned<'s>(&self, text: &'s str) -> Cow<'s, str> {
        (self.signs.as_ref()).map_or(Cow::Borrowed(text), |signs| signs.without(text))
    }

    /// Notes the pair `node`, written as `spelling` with the delimiter `mark`. Its content began at `from` of the open
    /// pairs, so each pair is counted once and a pair around another of its kind needs no search for its mark. Only a
    /// document with more than the earlier `losses` is read back.
    pub(super) fn note(
        &mut self,
        node: V<'_>,
        (spelling, mark): (&str, char),
        from: usize,
        losses: usize,
    ) {
        let mut ids = AddrSet::default();
        let (mut inner, mut holds_mark) = (0, false);
        let is_lone = self.open.len() == from + 1;
        for pair in self.open.drain(from..).rev() {
            if is_lone || ids.insert(pair.id) {
                inner += pair.count;
                holds_mark |= pair.mark == mark;
            }
        }
        let is_braced = spelling.starts_with(ch::LBRACE);
        let opener = if is_braced { 2 } else { 1 };
        let content = || spelling.get(opener..spelling.len() - opener);
        holds_mark = holds_mark || content().is_some_and(|content| content.contains(mark));
        if holds_mark || self.signs.is_some() {
            let pair = Pair {
                outline: (losses > self.reported).then(|| outline(spelling)),
                inner,
                is_braced,
                holds_mark,
            };
            self.written.insert(id(node), pair);
        }
        self.open.push(Inner {
            id: id(node),
            mark,
            count: inner + 1,
        });
    }

    pub(super) fn take_written(&mut self) -> AddrMap<usize, Pair> {
        self.open.clear();
        std::mem::take(&mut self.written)
    }
}

/// How many bytes at each end of a pair tell it from others of its length.
const ENDS: usize = 32;

/// What tells the pair `spelling` from others without a copy of it.
fn outline(spelling: &str) -> u64 {
    let bytes = spelling.as_bytes();
    // FNV-1a.
    (bytes.iter().take(ENDS).chain(bytes.iter().rev().take(ENDS)))
        .fold(bytes.len() as u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// Whether the parse of `source` holds a pair like each of `pairs`, by length and ends. Another pair can look the same,
/// and then the group keeps the spelling that it has without a trial.
pub(super) fn seem_whole(pairs: &AddrMap<usize, Pair>, parsed: V<'_>, source: &str) -> bool {
    let spans = Spans::of(parsed, source);
    let mut found: HashMap<u64, Vec<usize>> = HashMap::new();
    for (_, place) in &spans.nodes {
        let key = outline(source.get(place.clone()).unwrap_or_default());
        found.entry(key).or_default().push(spans.inner(place));
    }
    pairs.values().all(|pair| {
        let found = pair.outline.and_then(|look| found.get_mut(&look));
        found.is_some_and(|inner| {
            let at = inner.iter().position(|inner| *inner <= pair.inner);
            at.map(|at| inner.swap_remove(at)).is_some()
        })
    })
}

/// How each of the written `pairs` reads back at its place in the parse of `source`.
pub(super) fn fits(
    pairs: &AddrMap<usize, Pair>,
    places: &Places<'_>,
    parsed: V<'_>,
    source: &str,
) -> AddrMap<usize, Fit> {
    let read = Spans::of(parsed, source);
    let written = Spans::new(places.0.values().cloned().collect());
    let held = |id: &usize| {
        let Some((node, place)) = places.0.get(id) else {
            return Held::Nothing;
        };
        match read.at(place) {
            Some(found) if read.inner(place) <= written.inner(place) => {
                if same_attrs(*node, found) {
                    Held::WithAttrs
                } else {
                    Held::Whole
                }
            }
            _ if read.opens_at(place.start) => Held::Opener,
            _ => Held::Nothing,
        }
    };
    let fit = |(id, pair): (&usize, &Pair)| {
        let held = held(id);
        let fit = Fit {
            held,
            is_like_whole: held >= Held::Whole,
            is_braced: pair.is_braced,
            holds_mark: pair.holds_mark,
        };
        (*id, fit)
    };
    let mut fits: AddrMap<_, _> = pairs.iter().map(fit).collect();
    for id in alike_lost(&fits, places, source) {
        if let Some(fit) = fits.get_mut(&id) {
            fit.is_like_whole = false;
        }
    }
    fits
}

/// The whole pairs in `fits` with the spelling of a lost one. Only pairs of one [`outline`] are compared in full.
fn alike_lost(fits: &AddrMap<usize, Fit>, places: &Places<'_>, source: &str) -> Vec<usize> {
    let spelled = |id: &usize| source.get(places.0.get(id)?.1.clone());
    let all = (fits.iter()).filter_map(|(id, fit)| Some((*id, fit.is_whole(), spelled(id)?)));
    let (whole, lost): (Vec<_>, Vec<_>) = all.partition(|(_, is_whole, _)| *is_whole);
    let outlines = |pairs: &[(usize, bool, &str)]| -> HashSet<u64> {
        pairs
            .iter()
            .map(|(.., spelling)| outline(spelling))
            .collect()
    };
    let (whole_outlines, lost_outlines) = (outlines(&whole), outlines(&lost));
    let lost = lost.iter().map(|(.., spelling)| *spelling);
    let lost: HashSet<&str> = lost
        .filter(|spelling| whole_outlines.contains(&outline(spelling)))
        .collect();
    let is_alike =
        |spelling: &str| lost_outlines.contains(&outline(spelling)) && lost.contains(spelling);
    let alike = whole.iter().filter(|(.., spelling)| is_alike(spelling));
    alike.map(|(id, ..)| *id).collect()
}

/// The places of both delimiters of each pair.
pub(super) fn delimiters(
    pairs: &AddrMap<usize, Pair>,
    places: &Places<'_>,
) -> impl Iterator<Item = Range<usize>> {
    let placed = pairs.iter().filter_map(|(id, pair)| {
        let (_, place) = places.0.get(id)?;
        let len = pair.delimiter();
        Some([place.start..place.start + len, place.end - len..place.end])
    });
    placed.flatten()
}

fn same_attrs(node: V<'_>, found: V<'_>) -> bool {
    let attrs = |node: V<'_>| node.get("attrs").map(V::to_value).unwrap_or_default();
    trees_equal(V::Json(&attrs(node)), V::Json(&attrs(found)))
}

/// Pairs by their places. One pair stands in another or behind it.
struct Spans<'t> {
    nodes: Vec<(V<'t>, Range<usize>)>,
}

impl<'t> Spans<'t> {
    fn new(mut nodes: Vec<(V<'t>, Range<usize>)>) -> Self {
        nodes.sort_unstable_by_key(|(_, place)| (place.start, std::cmp::Reverse(place.end)));
        Self { nodes }
    }

    fn of(parsed: V<'t>, source: &str) -> Self {
        let mut nodes = Vec::new();
        let mut pending = vec![parsed];
        while let Some(node) = pending.pop() {
            nodes.extend(pair_place(node, source).map(|place| (node, place)));
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
        Self::new(nodes)
    }

    /// The first pair that starts at `start` or behind it.
    fn from(&self, start: usize) -> Option<&(V<'t>, Range<usize>)> {
        let at = self.nodes.partition_point(|(_, at)| at.start < start);
        self.nodes.get(at)
    }

    fn opens_at(&self, start: usize) -> bool {
        self.from(start)
            .is_some_and(|(_, place)| place.start == start)
    }

    fn at(&self, place: &Range<usize>) -> Option<V<'t>> {
        let (node, found) = self.from(place.start)?;
        (found == place).then_some(*node)
    }

    /// How many pairs stand in the one at `place`.
    fn inner(&self, place: &Range<usize>) -> usize {
        let before = |offset: usize| self.nodes.partition_point(|(_, at)| at.start < offset);
        before(place.end) - before(place.start + 1)
    }
}

pub(super) fn is_pair(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Emphasis | NodeKind::Strong)
}

/// The place of a parsed pair without its attributes.
fn pair_place(node: V<'_>, source: &str) -> Option<Range<usize>> {
    if !is_pair(node) {
        return None;
    }
    let (start, _) = span(node)?;
    let (_, content_end) = span(children(node).last()?)?;
    let is_braced = source.get(start..)?.starts_with(ch::LBRACE);
    Some(start..content_end + if is_braced { 2 } else { 1 })
}
