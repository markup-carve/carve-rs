//! Which blocks of a tree and of the parse of its source stand for each other.

use std::collections::HashMap;
use std::ops::Range;

/// A range of blocks of a tree and the range of the parse that stands for it.
pub(super) type Pair = (Range<usize>, Range<usize>);

/// The ranges of `from` and `to` that stand for each other. A block gives a range of its own where its key is that of a
/// block at the same distance from an end, or of no other block. A loss can split and drop blocks, so that equal counts say
/// nothing. A pair that `is_weak` joins the unpaired blocks beside it.
pub(super) fn pair_blocks(
    from: &[Option<u64>],
    to: &[Option<u64>],
    is_weak: impl Fn(usize, usize) -> bool,
) -> Vec<Pair> {
    let start = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let shortest = from.len().min(to.len()) - start;
    let ends = from.iter().rev().zip(to.iter().rev()).take(shortest);
    let end = ends.take_while(|(a, b)| a == b).count();
    let (from_end, to_end) = (from.len() - end, to.len() - end);
    let mut anchors: Vec<_> = (0..start).map(|at| (at, at)).collect();
    anchors.extend(unique_anchors(from, to, start..from_end, start..to_end));
    anchors.extend((from_end..from.len()).zip(to_end..to.len()));
    join_weak(&anchors, (from.len(), to.len()), is_weak)
}

/// As [`pair_blocks`] for keys that blocks share more often: only a key that each side holds once gives a pair, and a block
/// without a key gives none.
pub(super) fn pair_unique(from: &[Option<u64>], to: &[Option<u64>]) -> Vec<Pair> {
    let anchors = unique_anchors(from, to, 0..from.len(), 0..to.len());
    join_weak(&anchors, (from.len(), to.len()), |_, _| false)
}

/// What a range of its own is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Blocks between two pairs.
    Gap,
    Weak,
    Firm,
}

/// The ranges of `anchors` and those between them, up to `ends`.
fn join_weak(
    anchors: &[(usize, usize)],
    ends: (usize, usize),
    is_weak: impl Fn(usize, usize) -> bool,
) -> Vec<Pair> {
    let mut parts: Vec<(Part, Pair)> = Vec::with_capacity(anchors.len() + 1);
    let mut behind = (0, 0);
    for &(at, to_at) in anchors {
        if behind != (at, to_at) {
            parts.push((Part::Gap, (behind.0..at, behind.1..to_at)));
        }
        let part = if is_weak(at, to_at) {
            Part::Weak
        } else {
            Part::Firm
        };
        behind = (at + 1, to_at + 1);
        parts.push((part, (at..behind.0, to_at..behind.1)));
    }
    if behind != ends {
        parts.push((Part::Gap, (behind.0..ends.0, behind.1..ends.1)));
    }
    let mut pairs = Vec::with_capacity(parts.len());
    for group in parts.chunk_by(|a, b| a.0 != Part::Firm && b.0 != Part::Firm) {
        match group {
            [(_, first), .., (_, last)] if group.iter().any(|(part, _)| *part == Part::Gap) => {
                pairs.push((first.0.start..last.0.end, first.1.start..last.1.end));
            }
            _ => pairs.extend(group.iter().map(|(_, pair)| pair.clone())),
        }
    }
    pairs
}

/// The places of the codes that each range holds once, in the order of both.
fn unique_anchors(
    from: &[Option<u64>],
    to: &[Option<u64>],
    from_at: Range<usize>,
    to_at: Range<usize>,
) -> Vec<(usize, usize)> {
    let mut places: HashMap<u64, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for at in from_at.clone() {
        if let Some(Some(code)) = from.get(at) {
            places.entry(*code).or_default().0.push(at);
        }
    }
    for at in to_at {
        if let Some((_, held)) = to.get(at).and_then(|code| places.get_mut(&(*code)?)) {
            held.push(at);
        }
    }
    let unique = from_at.filter_map(|at| match places.get(&(*from.get(at)?)?)? {
        (held, to_held) if held.len() == 1 => match to_held.as_slice() {
            [to_at] => Some((at, *to_at)),
            _ => None,
        },
        _ => None,
    });
    longest_rising(&unique.collect::<Vec<_>>())
}

/// The longest part of `pairs`, which rise in their first place, that rises in the second one too.
fn longest_rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // For each length, the pair with the lowest end; for each pair, the one before it.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = Vec::with_capacity(pairs.len());
    let second = |at: usize| pairs.get(at).map(|pair| pair.1);
    for (at, pair) in pairs.iter().enumerate() {
        let length = ends.partition_point(|end| second(*end) < Some(pair.1));
        before.push(
            length
                .checked_sub(1)
                .and_then(|last| ends.get(last).copied()),
        );
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let next = |at: &usize| before.get(*at).copied().flatten();
    let chain = std::iter::successors(ends.last().copied(), next);
    let mut rising: Vec<_> = chain.filter_map(|at| pairs.get(at).copied()).collect();
    rising.reverse();
    rising
}

#[cfg(test)]
mod tests {
    use super::{longest_rising, pair_blocks, pair_unique};

    fn keys(blocks: &[u64]) -> Vec<Option<u64>> {
        blocks.iter().copied().map(Some).collect()
    }

    #[test]
    fn a_block_that_occurs_twice_on_one_side_is_no_anchor() {
        let pairs = pair_blocks(&keys(&[1, 2, 3]), &keys(&[4, 2, 2]), |_, _| false);
        assert_eq!(pairs, [(0..3, 0..3)]);
    }

    #[test]
    fn a_block_of_its_own_splits_the_ranges() {
        let (from, to) = (keys(&[1, 9, 2, 8, 3]), keys(&[1, 2, 7, 6, 3]));
        let pairs = pair_blocks(&from, &to, |_, _| false);
        let wanted = [
            (0..1, 0..1),
            (1..2, 1..1),
            (2..3, 1..2),
            (3..4, 2..4),
            (4..5, 4..5),
        ];
        assert_eq!(pairs, wanted);
    }

    #[test]
    fn weak_pairs_join_the_gaps_beside_them() {
        let (from, to) = (keys(&[1, 9, 2, 8, 3]), keys(&[1, 2, 7, 6, 3]));
        let pairs = pair_blocks(&from, &to, |at, _| at == 2 || at == 4);
        assert_eq!(pairs, [(0..1, 0..1), (1..5, 1..5)]);
        // Without a gap beside it, a weak pair stands alone.
        let pairs = pair_blocks(&from, &from, |_, _| true);
        assert_eq!(pairs.len(), 5);
        // A gap behind the last one joins all in front of it.
        let pairs = pair_blocks(&keys(&[1, 2, 3]), &keys(&[1, 2]), |_, _| true);
        assert_eq!(pairs, [(0..3, 0..2)]);
    }

    #[test]
    fn a_shared_or_missing_key_gives_no_unique_pair() {
        assert_eq!(pair_unique(&keys(&[1, 1]), &keys(&[1, 1])), [(0..2, 0..2)]);
        assert_eq!(pair_unique(&[None], &[None]), [(0..1, 0..1)]);
        let pairs = pair_unique(&keys(&[7, 1]), &keys(&[1]));
        assert_eq!(pairs, [(0..1, 0..0), (1..2, 0..1)]);
    }

    #[test]
    fn a_moved_block_leaves_the_longest_order() {
        let pairs = [(0, 5), (1, 1), (2, 2), (3, 0), (4, 3)];
        assert_eq!(longest_rising(&pairs), [(1, 1), (2, 2), (4, 3)]);
    }
}
