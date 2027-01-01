//! The written emphasis and strong of a group, and their match with those of a parse.

use super::node::{attrs, children, for_each_slot, id, kind, span};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::grammar::ch;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The emphasis and strong whose form a parse of their group decides.
#[derive(Clone, Default)]
pub(super) struct PairForms {
    /// Whether the pair is braced, for each that does not take the form of C2-W-069.
    pub(super) braces: AddrMap<usize, bool>,
    /// The last write of each pair of the group that holds its own mark.
    written: AddrMap<usize, Pair>,
    /// Every pair of the group in the order of the writes, a pair behind those it holds.
    log: Vec<usize>,
    /// The losses of the groups before.
    reported: usize,
    /// The characters that the trials of the document parsed.
    pub(super) work: usize,
}

/// How a pair was written.
#[derive(Clone)]
pub(super) struct Pair {
    /// `None` where the group had no loss yet.
    pub(super) spelling: Option<String>,
    /// How many pairs it holds.
    inner: usize,
    is_braced: bool,
}

/// How a pair reads back.
#[derive(Clone, Copy)]
pub(super) struct Fit {
    /// Whether the parse holds it from its opener to its closer, with no pair in it that the tree lacks.
    pub(super) is_whole: bool,
    pub(super) is_braced: bool,
    /// The [`tree_hash`] of the parsed attributes.
    pub(super) attrs: u64,
}

impl PairForms {
    /// Forgets the earlier groups, whose losses end at `reported`.
    pub(super) fn start_group(&mut self, reported: usize) {
        self.reported = reported;
        if !self.log.is_empty() {
            self.take_written();
        }
        if !self.braces.is_empty() {
            self.braces.clear();
        }
    }

    /// Where the pairs begin that a pair about to be written holds.
    pub(super) fn mark(&self) -> usize {
        self.log.len()
    }

    /// Notes the pair `node`, written as `spelling` with the delimiter `mark`. Its content began at `from` in the log.
    /// The spelling is kept only where the document has more than the earlier `losses`, as no other group is read back.
    pub(super) fn note(
        &mut self,
        node: V<'_>,
        (spelling, mark): (&str, char),
        from: usize,
        losses: usize,
    ) {
        let is_braced = spelling.starts_with(ch::LBRACE);
        let opener = if is_braced { 2 } else { 1 };
        let content = spelling.get(opener..spelling.len() - opener);
        if content.is_some_and(|content| content.contains(mark)) {
            let held: AddrSet<_> = self.log.iter().skip(from).copied().collect();
            let pair = Pair {
                spelling: (losses > self.reported).then(|| spelling.to_string()),
                inner: held.len(),
                is_braced,
            };
            self.written.insert(id(node), pair);
        }
        self.log.push(id(node));
    }

    pub(super) fn take_written(&mut self) -> AddrMap<usize, Pair> {
        self.log.clear();
        std::mem::take(&mut self.written)
    }
}

/// The pairs of one spelling that the parse still has to show, and how many pairs each holds.
struct Missing {
    count: usize,
    inner: usize,
    attrs: u64,
}

/// How each of the written `pairs` reads back in the parse of `source`. Pairs of one spelling count together. The last
/// step of the write adds backslashes, so a pair that is not there as written may be there with other ones.
pub(super) fn fits(
    pairs: &AddrMap<usize, Pair>,
    parsed: V<'_>,
    source: &str,
) -> AddrMap<usize, Fit> {
    let keys: Vec<_> = (pairs.iter())
        .map(|(id, pair)| {
            let exact = unprefixed(pair.spelling.as_deref().unwrap_or_default());
            let plain = exact.replace('\\', "");
            (*id, pair, exact, plain)
        })
        .collect();
    let mut exact: HashMap<&str, Missing> = HashMap::new();
    for (_, pair, key, _) in &keys {
        want(&mut exact, key, pair.inner, 1);
    }
    let mut others = Vec::new();
    let mut pending = vec![parsed];
    while let Some(node) = pending.pop() {
        if let Some(spelling) = pair_spelling(node, source) {
            let spelling = unprefixed(spelling);
            if !meet(&mut exact, &spelling, node) {
                others.push((node, spelling));
            }
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    let mut plain: HashMap<&str, Missing> = HashMap::new();
    let mut counted: AddrSet<*const u8> = AddrSet::default();
    for (_, pair, key, loose) in &keys {
        if let Some((known, missing)) = exact.get_key_value(key.as_str())
            && counted.insert(known.as_ptr())
        {
            want(&mut plain, loose, pair.inner, missing.count);
        }
    }
    for (node, spelling) in others {
        meet(&mut plain, &spelling.replace('\\', ""), node);
    }
    let fit = |pair: &Pair, key: &str, loose: &str| {
        let places = [exact.get(key), plain.get(loose)];
        let met = places.into_iter().flatten().find(|left| left.count == 0);
        Fit {
            is_whole: pair.spelling.is_some() && met.is_some(),
            is_braced: pair.is_braced,
            attrs: met.map_or(0, |met| met.attrs),
        }
    };
    (keys.iter())
        .map(|(id, pair, key, loose)| (*id, fit(pair, key, loose)))
        .collect()
}

fn want<'k>(missing: &mut HashMap<&'k str, Missing>, key: &'k str, inner: usize, count: usize) {
    let entry = missing.entry(key).or_insert(Missing {
        count: 0,
        inner,
        attrs: 0,
    });
    entry.count += count;
}

/// Counts the parsed pair `node` as one of `missing`.
fn meet(missing: &mut HashMap<&str, Missing>, key: &str, node: V<'_>) -> bool {
    let Some(wanted) = missing.get_mut(key) else {
        return false;
    };
    if wanted.count == 0 || inner_pairs(node) > wanted.inner {
        return false;
    }
    wanted.count -= 1;
    wanted.attrs = attrs(node).map_or(0, tree_hash);
    true
}

/// How many pairs `node` holds.
fn inner_pairs(node: V<'_>) -> usize {
    let mut count = 0;
    let mut pending = vec![node];
    while let Some(outer) = pending.pop() {
        for_each_slot(outer, false, &mut |slot, _, _| {
            count += slot.iter().filter(|inner| is_pair(*inner)).count();
            pending.extend(slot.iter());
        });
    }
    count
}

fn is_pair(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Emphasis | NodeKind::Strong)
}

/// The source of a parsed pair without its attributes.
fn pair_spelling<'s>(node: V<'_>, source: &'s str) -> Option<&'s str> {
    if !is_pair(node) {
        return None;
    }
    let (start, _) = span(node)?;
    let (_, content_end) = span(children(node).last()?)?;
    let is_braced = source.get(start..)?.starts_with(ch::LBRACE);
    source.get(start..content_end + if is_braced { 2 } else { 1 })
}

/// `spelling` without what its container writes before its later lines.
fn unprefixed(spelling: &str) -> String {
    let mut lines = spelling.split('\n');
    let mut out = lines.next().unwrap_or_default().to_string();
    for line in lines {
        out.push('\n');
        out.push_str(line.trim_start_matches([' ', '\t', '>']));
    }
    out
}

/// A hash of `value` with all below it but the positions.
pub(super) fn tree_hash(value: V<'_>) -> u64 {
    subtree_hashes(value, &mut |_, _| ())
}

/// [`tree_hash`], with that of each object in `value` given to `visit`.
pub(super) fn subtree_hashes<'t>(value: V<'t>, visit: &mut dyn FnMut(V<'t>, u64)) -> u64 {
    let mut hasher = DefaultHasher::new();
    if let Some(text) = value.as_str() {
        text.hash(&mut hasher);
    } else if let Some(items) = value.as_array() {
        for item in items {
            subtree_hashes(item, visit).hash(&mut hasher);
        }
    } else if value.is_object() {
        value.each(&mut |name, field| {
            if name != "pos" {
                (name, subtree_hashes(field, visit)).hash(&mut hasher);
            }
        });
        visit(value, hasher.finish());
    } else {
        (value.as_bool(), value.as_i64()).hash(&mut hasher);
    }
    hasher.finish()
}
