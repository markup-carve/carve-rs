//! The shortest edit script between two runs of codes (Myers, "An O(ND) Difference Algorithm"), bounded in its work.

/// Edits searched at most; the search keeps one row for each.
const MAX_EDITS: usize = 600;

/// Codes times edits searched at most, so that a long run with many edits stays linear.
const MAX_WORK: usize = 8_000_000;

/// The furthest place on each diagonal after one number of edits. The diagonal `d` stands at `d + edits`, so a move
/// to the row before keeps the index for an insertion and takes one off it for a deletion.
type Row = Vec<usize>;

/// For each code of `from`, the place of the code of `to` that it is aligned with. `None` past the bounds.
pub(super) fn align_runs(from: &[i32], to: &[i32]) -> Option<Vec<Option<usize>>> {
    let start = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let (from_rest, to_rest) = (from.get(start..)?, to.get(start..)?);
    let ends = from_rest.iter().rev().zip(to_rest.iter().rev());
    let end = ends.take_while(|(a, b)| a == b).count();
    let from_middle = from_rest.get(..from_rest.len() - end)?;
    let to_middle = to_rest.get(..to_rest.len() - end)?;
    let rows = search_rows(from_middle, to_middle)?;
    let mut targets: Vec<Option<usize>> = (0..start).map(Some).collect();
    let middle = trace_rows(&rows, from_middle.len(), to_middle.len());
    targets.extend(middle.into_iter().map(|at| at.map(|at| start + at)));
    targets.extend((to.len() - end..to.len()).map(Some));
    slide_gaps(from, &mut targets);
    Some(targets)
}

/// Moves each run of unaligned codes as far back as equal codes allow: of equal characters, a line end takes the last.
fn slide_gaps(from: &[i32], targets: &mut [Option<usize>]) {
    // The unaligned run directly before `place` starts at `gap`.
    let mut gap = 0;
    for place in 0..targets.len() {
        if targets.get(place).copied().flatten().is_none() {
            continue;
        }
        // A code below zero is a mark, not a character.
        if gap < place && from.get(gap) == from.get(place) && from.get(gap) >= Some(&0) {
            targets.swap(gap, place);
            gap += 1;
        } else {
            gap = place + 1;
        }
    }
}

/// The rows up to the first that reaches both ends.
fn search_rows(from: &[i32], to: &[i32]) -> Option<Vec<Row>> {
    let total = from.len() + to.len();
    let limit = MAX_EDITS.min(total).min(MAX_WORK / (total + 1));
    let mut rows: Vec<Row> = Vec::new();
    for edits in 0..=limit {
        let mut row = vec![0; 2 * edits + 1];
        for at in (0..=2 * edits).step_by(2) {
            let mut x = rows.last().map_or(0, |last| furthest(last, at));
            // The place in `to`, which is `x` less the diagonal.
            while let Some(y) = (x + edits).checked_sub(at)
                && x < from.len()
                && from.get(x) == to.get(y)
            {
                x += 1;
            }
            if let Some(place) = row.get_mut(at) {
                *place = x;
            }
            if x >= from.len() && from.len() + edits == to.len() + at {
                rows.push(row);
                return Some(rows);
            }
        }
        rows.push(row);
    }
    None
}

/// Whether the script reaches the diagonal at `at` of a row by an insertion behind the row `last`.
fn inserts(last: &Row, at: usize) -> bool {
    match at.checked_sub(2) {
        None => true,
        Some(deleted) => last.get(at).is_some_and(|x| last.get(deleted) < Some(x)),
    }
}

fn furthest(last: &Row, at: usize) -> usize {
    if inserts(last, at) {
        last.get(at).copied().unwrap_or_default()
    } else {
        let deleted = at.checked_sub(2).and_then(|at| last.get(at));
        deleted.map_or(0, |x| x + 1)
    }
}

/// For each of the `width` codes, the place of the one of the `height` codes that the script keeps it as.
fn trace_rows(rows: &[Row], width: usize, height: usize) -> Vec<Option<usize>> {
    let mut targets = vec![None; width];
    let (mut x, mut y) = (width, height);
    for (edits, _) in rows.iter().enumerate().rev() {
        let last = edits.checked_sub(1).and_then(|edits| rows.get(edits));
        let at = x + edits - y;
        let before = last.map_or(0, |last| furthest(last, at));
        while x > before {
            x -= 1;
            y -= 1;
            if let Some(target) = targets.get_mut(x) {
                *target = Some(y);
            }
        }
        match last {
            Some(last) if inserts(last, at) => y -= 1,
            Some(_) => x -= 1,
            None => {}
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::{MAX_EDITS, align_runs};

    /// The length of the longest common subsequence.
    fn common_length(from: &[i32], to: &[i32]) -> usize {
        let mut last = vec![0; to.len() + 1];
        for a in from {
            let mut row = vec![0];
            let mut longest = 0;
            for ((b, before), above) in to.iter().zip(&last).zip(last.iter().skip(1)) {
                let kept = if a == b { before + 1 } else { 0 };
                longest = kept.max(*above).max(longest);
                row.push(longest);
            }
            last = row;
        }
        last.last().copied().unwrap_or_default()
    }

    #[test]
    fn a_script_keeps_the_most_codes_in_order() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            i32::try_from(seed % bound).unwrap_or(0)
        };
        for round in 0..20_000_u32 {
            let alphabet = u64::from(round % 4 + 1);
            let mut run = || -> Vec<i32> { (0..next(12)).map(|_| next(alphabet)).collect() };
            let (from, to) = (run(), run());
            let targets = align_runs(&from, &to).unwrap_or_default();
            assert_eq!(targets.len(), from.len());
            let kept: Vec<_> = (from.iter().zip(&targets))
                .filter_map(|(code, target)| target.map(|at| (*code, at)))
                .collect();
            assert!(kept.iter().all(|(code, at)| to.get(*at) == Some(code)));
            assert!(kept.is_sorted_by(|(_, a), (_, b)| a < b));
            assert_eq!(kept.len(), common_length(&from, &to), "{from:?} {to:?}");
        }
    }

    #[test]
    fn too_many_edits_give_nothing() {
        let run = |code| vec![code; MAX_EDITS];
        assert_eq!(align_runs(&run(1), &run(2)), None);
    }

    #[test]
    fn of_equal_codes_the_last_one_is_lost() {
        let targets = align_runs(&[5, 5, 5], &[5, 5]);
        assert_eq!(targets, Some(vec![Some(0), Some(1), None]));
    }
}
