//! C2-H-220, C2-H-221: the anchors of a longest common subsequence of two lists, earliest old
//! index first, then earliest new index, within the pair budget.

use std::collections::{HashMap, HashSet};

/// C2-H-220: the most old by new item pairs between the common leading and trailing runs that
/// are aligned.
pub(super) const PAIR_BUDGET: usize = 4_000_000;

/// The anchors of two lists, as `(old index, new index)` in order.
pub(super) struct Alignment {
    pub(super) anchors: Vec<(usize, usize)>,
    /// False past the budget: the anchors are only the common runs, and the items between them
    /// are deleted, then inserted, never paired.
    pub(super) aligned: bool,
}

/// The common leading run, then the common trailing run of what is left.
#[derive(Clone, Copy)]
pub(super) struct Runs {
    head: usize,
    tail: usize,
}

impl Runs {
    pub(super) fn of<T: PartialEq>(old: &[T], next: &[T]) -> Self {
        let head = old.iter().zip(next).take_while(|(a, b)| a == b).count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(next[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Self { head, tail }
    }

    /// The comparison work left between the runs of two lists with these lengths.
    pub(super) fn middle_pairs(self, old: usize, next: usize) -> usize {
        (old - self.head - self.tail).saturating_mul(next - self.head - self.tail)
    }
}

pub(super) fn align<T: PartialEq>(old: &[T], next: &[T]) -> Alignment {
    align_between(old, next, Runs::of(old, next))
}

/// [`align`] with the common runs of the two lists.
pub(super) fn align_between<T: PartialEq>(old: &[T], next: &[T], runs: Runs) -> Alignment {
    let old_end = old.len() - runs.tail;
    let new_end = next.len() - runs.tail;
    let mut anchors: Vec<(usize, usize)> = (0..runs.head).map(|k| (k, k)).collect();
    if (old_end - runs.head).saturating_mul(new_end - runs.head) > PAIR_BUDGET {
        anchors.extend((0..runs.tail).map(|k| (old_end + k, new_end + k)));
        return Alignment {
            anchors,
            aligned: false,
        };
    }
    let (mut i, mut j) = (runs.head, runs.head);
    if old_end > runs.head && new_end > runs.head {
        let table = Directions::new(old, next, runs, old_end, new_end);
        (i, j) = table.walk(runs.head, &mut anchors);
    }
    embed_rest(old, next, i, j, &mut anchors);
    Alignment {
        anchors,
        aligned: true,
    }
}

/// Exact LCS when no authored item repeats on either side. Each match is a unique pair;
/// its longest increasing subsequence has the same earliest-old tie rule as `align`.
pub(super) fn align_unique<T: PartialEq>(
    old: &[T],
    next: &[T],
    old_hashes: &[u64],
    next_hashes: &[u64],
) -> Option<Alignment> {
    let runs = Runs::of(old, next);
    let middle_old = old.len() - runs.head - runs.tail;
    let middle_next = next.len() - runs.head - runs.tail;
    if middle_old.saturating_mul(middle_next) > PAIR_BUDGET {
        return None;
    }
    let pairs = unique_pairs(old, next, old_hashes, next_hashes)?;
    let anchors = earliest_increasing(&pairs, next.len());
    Some(Alignment {
        anchors,
        aligned: true,
    })
}

fn unique_pairs<T: PartialEq>(
    old: &[T],
    next: &[T],
    old_hashes: &[u64],
    next_hashes: &[u64],
) -> Option<Vec<(usize, usize)>> {
    let mut positions = HashMap::new();
    for (index, key) in next_hashes.iter().enumerate() {
        if positions.insert(*key, index).is_some() {
            return None;
        }
    }
    let mut seen = HashSet::new();
    let mut pairs = Vec::new();
    for (index, key) in old_hashes.iter().enumerate() {
        if !seen.insert(*key) {
            return None;
        }
        if let Some(&other) = positions.get(key) {
            if old[index] != next[other] {
                return None;
            }
            pairs.push((index, other));
        }
    }
    Some(pairs)
}

fn earliest_increasing(pairs: &[(usize, usize)], width: usize) -> Vec<(usize, usize)> {
    let mut tree = Fenwick::new(width);
    let mut lengths = vec![0usize; pairs.len()];
    for (index, &(_, column)) in pairs.iter().enumerate().rev() {
        let reversed = width - column;
        lengths[index] = 1 + tree.max(reversed - 1);
        tree.raise(reversed, lengths[index]);
    }
    let mut left = tree.max(width);
    let mut last = None;
    let mut anchors = Vec::with_capacity(left);
    for (index, &(row, column)) in pairs.iter().enumerate() {
        if left > 0 && last.is_none_or(|last| column > last) && lengths[index] >= left {
            anchors.push((row, column));
            last = Some(column);
            left -= 1;
        }
    }
    anchors
}

struct Fenwick {
    tree: Vec<usize>,
}

impl Fenwick {
    fn new(width: usize) -> Self {
        Self {
            tree: vec![0; width + 1],
        }
    }

    fn max(&self, mut at: usize) -> usize {
        let mut best = 0;
        while at > 0 {
            best = best.max(self.tree[at]);
            at &= at - 1;
        }
        best
    }

    fn raise(&mut self, mut at: usize, value: usize) {
        while at < self.tree.len() {
            self.tree[at] = self.tree[at].max(value);
            at += at & (!at + 1);
        }
    }
}

#[cfg(test)]
mod unique_tests;

/// Two direction bits per cell between the common runs: 2 takes the pair, 1 moves right in the
/// new list, 0 moves down in the old list.
struct Directions {
    bits: Vec<u8>,
    rows: usize,
    width: usize,
}

impl Directions {
    /// Scores leave out the trailing run, which adds the same length to every cell; past the last
    /// column an old item can still pair with the first item of that run.
    fn new<T: PartialEq>(
        old: &[T],
        next: &[T],
        runs: Runs,
        old_end: usize,
        new_end: usize,
    ) -> Self {
        let old = &old[runs.head..old_end];
        let tail_first = next.get(new_end);
        let next = &next[runs.head..new_end];
        let width = next.len();
        let mut bits = vec![0u8; (old.len() * width).div_ceil(4)];
        let mut following = vec![0u32; width + 1];
        let mut current = vec![0u32; width + 1];
        for (i, item) in old.iter().enumerate().rev() {
            let mut can_match_right = tail_first == Some(item);
            for (j, other) in next.iter().enumerate().rev() {
                let diagonal = item == other;
                let value = if diagonal {
                    following[j + 1] + 1
                } else {
                    following[j].max(current[j + 1])
                };
                current[j] = value;
                let can_match = diagonal || (value == current[j + 1] && can_match_right);
                let at = i * width + j;
                bits[at >> 2] |= (if diagonal { 2 } else { u8::from(can_match) }) << ((at & 3) * 2);
                can_match_right = can_match;
            }
            std::mem::swap(&mut following, &mut current);
        }
        Self {
            bits,
            rows: old.len(),
            width,
        }
    }

    /// Follows the directions until the walk leaves the cells; returns where it left, as whole
    /// list indices.
    fn walk(&self, head: usize, anchors: &mut Vec<(usize, usize)>) -> (usize, usize) {
        let (mut i, mut j) = (0, 0);
        while i < self.rows && j < self.width {
            let at = i * self.width + j;
            match (self.bits[at >> 2] >> ((at & 3) * 2)) & 3 {
                2 => {
                    anchors.push((head + i, head + j));
                    i += 1;
                    j += 1;
                }
                1 => j += 1,
                _ => i += 1,
            }
        }
        (head + i, head + j)
    }
}

/// Past the cells between the common runs, the shorter rest is a suffix of the longer one, so its
/// earliest embedding pairs every item of it.
fn embed_rest<T: PartialEq>(
    old: &[T],
    next: &[T],
    mut i: usize,
    mut j: usize,
    anchors: &mut Vec<(usize, usize)>,
) {
    let old_shorter = old.len() - i <= next.len() - j;
    while i < old.len() && j < next.len() {
        if old[i] == next[j] {
            anchors.push((i, j));
            i += 1;
            j += 1;
        } else if old_shorter {
            j += 1;
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PAIR_BUDGET, align};

    /// The exact earliest-index LCS over the whole lists, without runs or budget.
    fn reference(old: &[u8], next: &[u8]) -> Vec<(usize, usize)> {
        let width = next.len() + 1;
        let mut score = vec![0u32; (old.len() + 1) * width];
        for i in (0..old.len()).rev() {
            for j in (0..next.len()).rev() {
                score[i * width + j] = if old[i] == next[j] {
                    score[(i + 1) * width + j + 1] + 1
                } else {
                    score[(i + 1) * width + j].max(score[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j, mut out) = (0, 0, Vec::new());
        while score[i * width + j] > 0 {
            let left = score[i * width + j];
            let found = (i..old.len())
                .take_while(|&oi| score[oi * width + j] == left)
                .find_map(|oi| {
                    (j..next.len())
                        .find(|&nj| {
                            old[oi] == next[nj] && score[(oi + 1) * width + nj + 1] == left - 1
                        })
                        .map(|nj| (oi, nj))
                });
            let Some((oi, nj)) = found else { break };
            out.push((oi, nj));
            (i, j) = (oi + 1, nj + 1);
        }
        out
    }

    #[test]
    fn dr_024_the_earliest_new_item_pairs_where_both_lists_end_alike() {
        let found = align(b"a".as_slice(), b"caa".as_slice());
        assert!(found.aligned);
        assert_eq!(found.anchors, [(0, 1)]);
    }

    #[test]
    fn random_lists_match_the_whole_list_reference() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next_u8 = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            u8::try_from(seed % bound).unwrap_or(0)
        };
        for round in 0..20_000_u32 {
            let alphabet = u64::from(round % 4 + 1);
            let old: Vec<u8> = (0..next_u8(12)).map(|_| next_u8(alphabet)).collect();
            let next: Vec<u8> = (0..next_u8(12)).map(|_| next_u8(alphabet)).collect();
            let found = align(&old, &next);
            assert!(found.aligned);
            assert_eq!(found.anchors, reference(&old, &next), "{old:?} {next:?}");
        }
    }

    #[test]
    fn past_the_budget_only_the_common_runs_are_anchors() {
        let old: Vec<u32> = [7]
            .into_iter()
            .chain((0..2_000).map(|k| 1 + k % 2))
            .chain([9])
            .collect();
        let at: Vec<u32> = [7]
            .into_iter()
            .chain((0..2_000).map(|k| 3 + k % 2))
            .chain([9])
            .collect();
        assert_eq!(2_000 * 2_000, PAIR_BUDGET);
        assert!(align(&old, &at).aligned);
        let mut over = at.clone();
        over.insert(1, 4);
        let found = align(&old, &over);
        assert!(!found.aligned);
        assert_eq!(found.anchors, [(0, 0), (2_001, 2_002)]);
    }
}
