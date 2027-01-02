//! Where the emphasis and strong of a group stand in its source. A write that is thrown away puts a sign of its own inside
//! both delimiters of each pair, so equal text elsewhere is never taken for the pair.

use super::node::{for_each_slot, id};
use super::pair_spans::is_pair;
use crate::hash::AddrMap;
use crate::view::{Arr, V};
use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;

/// The supplementary private-use characters, of which a sign is one that the source does not hold.
const SIGNS: std::ops::RangeInclusive<char> = '\u{F0000}'..='\u{10FFFD}';

/// The sign of each pair of a group.
#[derive(Clone)]
pub(super) struct Signs<'t> {
    of: AddrMap<usize, char>,
    pairs: Vec<V<'t>>,
    /// The signs in the order of `pairs`.
    issued: Vec<char>,
}

/// The place of each pair of one spelling, from its opener to behind its closer.
#[derive(Default)]
pub(super) struct Places<'t>(pub(super) AddrMap<usize, (V<'t>, Range<usize>)>);

impl<'t> Signs<'t> {
    /// The signs for a write of `group` that gives `source`, or `None` with more pairs than signs.
    pub(super) fn of(group: Arr<'t>, source: &str) -> Option<Self> {
        let taken: HashSet<char> = source.chars().filter(|c| SIGNS.contains(c)).collect();
        let mut free = SIGNS.filter(|sign| !taken.contains(sign));
        let mut signs = Self {
            of: AddrMap::default(),
            pairs: Vec::new(),
            issued: Vec::new(),
        };
        let mut pending: Vec<_> = group.iter().collect();
        while let Some(node) = pending.pop() {
            if is_pair(node) {
                let sign = free.next()?;
                signs.of.insert(id(node), sign);
                signs.pairs.push(node);
                signs.issued.push(sign);
            }
            for_each_slot(node, true, &mut |slot, _, _| pending.extend(slot.iter()));
        }
        Some(signs)
    }

    pub(super) fn sign(&self, pair: usize) -> Option<char> {
        self.of.get(&pair).copied()
    }

    /// The pair of `sign`, by its index. The signs were issued in ascending order.
    fn pair(&self, sign: char) -> Option<usize> {
        self.issued.binary_search(&sign).ok()
    }

    pub(super) fn without<'s>(&self, text: &'s str) -> Cow<'s, str> {
        if !text.contains(|c| self.pair(c).is_some()) {
            return text.into();
        }
        (text.chars().filter(|c| self.pair(*c).is_none()))
            .collect::<String>()
            .into()
    }

    /// `signed` without its signs, and the places they give. `opener` is the length of the delimiter in front of the sign
    /// of a pair. A pair without exactly two signs has no place.
    pub(super) fn places(
        &self,
        signed: &str,
        opener: impl Fn(usize) -> Option<usize>,
    ) -> (String, Places<'t>) {
        let mut found: Vec<Vec<usize>> = vec![Vec::new(); self.pairs.len()];
        let mut plain = String::with_capacity(signed.len());
        for c in signed.chars() {
            match self.pair(c).and_then(|pair| found.get_mut(pair)) {
                Some(places) => places.push(plain.len()),
                None => plain.push(c),
            }
        }
        let placed = self.pairs.iter().zip(found).filter_map(|(pair, found)| {
            let [start, end] = found.try_into().ok()?;
            let opener = opener(id(*pair))?;
            let place = start.checked_sub(opener)?..end + opener;
            Some((id(*pair), (*pair, place)))
        });
        let places = Places(placed.collect());
        (plain, places)
    }
}

impl Places<'_> {
    /// The innermost pair around each offset, which has to be asked for in ascending order.
    pub(super) fn around(&self) -> impl FnMut(usize) -> Option<usize> {
        let mut places: Vec<_> = (self.0.iter())
            .map(|(id, (_, place))| (place.start, Reverse(place.end), *id))
            .collect();
        places.sort_unstable();
        let mut places = places.into_iter().peekable();
        let mut open: Vec<(usize, usize)> = Vec::new();
        move |at| {
            while let Some((_, Reverse(end), id)) = places.next_if(|(start, ..)| *start <= at) {
                while open.pop_if(|(before, _)| *before < end).is_some() {}
                open.push((end, id));
            }
            while open.pop_if(|(end, _)| *end <= at).is_some() {}
            open.last().map(|(_, id)| *id)
        }
    }

    /// The places in `source`, which is `written` with more backslashes. There are none in any other source.
    pub(super) fn moved(mut self, written: &str, source: &str) -> Self {
        if written == source {
            return self;
        }
        let places = self.0.values_mut();
        let mut edges: Vec<&mut usize> = places
            .flat_map(|(_, place)| [&mut place.start, &mut place.end])
            .collect();
        edges.sort_unstable();
        let mut edges = edges.into_iter().peekable();
        let mut behind = source.bytes().enumerate();
        let mut last = 0;
        for (at, byte) in written.bytes().enumerate() {
            // An edge stands behind the character before it, so a backslash in front of a delimiter is not skipped.
            while let Some(edge) = edges.next_if(|edge| **edge <= at) {
                *edge = last;
            }
            let found = behind.find(|(_, found)| *found == byte || *found != b'\\');
            match found {
                Some((to, found)) if found == byte => last = to + 1,
                _ => return Self::default(),
            }
        }
        edges.for_each(|edge| *edge = last);
        if behind.any(|(_, left)| left != b'\\') {
            return Self::default();
        }
        self
    }
}
