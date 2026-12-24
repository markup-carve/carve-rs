//! The source order of C2-W-164, for a lint record and for the parse findings of a format call (C2-W-165).

use crate::api::Entry;
use crate::diagnostic::Diagnostic;
use std::cmp::Ordering;

/// An entry of a record that has a place in the source.
pub(crate) trait Placed {
    /// The start of each include site from the input inward.
    fn sites(&self) -> impl Iterator<Item = usize>;
    fn code(&self) -> &str;
    /// The start and end of the entry's own range.
    fn range(&self) -> Option<(usize, usize)>;
}

impl Placed for Diagnostic {
    fn sites(&self) -> impl Iterator<Item = usize> {
        self.included_by.iter().map(|site| site.start_offset)
    }

    fn code(&self) -> &str {
        self.code
    }

    fn range(&self) -> Option<(usize, usize)> {
        self.pos.map(|pos| (pos.start(), pos.end()))
    }
}

impl Placed for Entry {
    fn sites(&self) -> impl Iterator<Item = usize> {
        self.included_by.iter().map(|site| site.range.start_offset)
    }

    fn code(&self) -> &str {
        self.code.as_str()
    }

    fn range(&self) -> Option<(usize, usize)> {
        self.range
            .map(|range| (range.start_offset, range.end_offset))
    }
}

/// The include sites, then the entry's own start. A chain that is the beginning of another
/// comes first, so an include's own entries come before the entries of the file it reads; an
/// entry without a range comes after the ranged entries of its file.
fn starts(entry: &impl Placed) -> impl Iterator<Item = usize> {
    let own = entry.range().map_or(usize::MAX, |(start, _)| start);
    entry.sites().chain(std::iter::once(own))
}

fn compare<E: Placed>(a: &E, b: &E) -> Ordering {
    let end = |entry: &E| entry.range().map_or(0, |(_, end)| end);
    starts(a)
        .cmp(starts(b))
        .then_with(|| a.code().cmp(b.code()))
        .then_with(|| end(a).cmp(&end(b)))
}

/// Sorts by start, then code, then end; the sort is stable, so entries alike in all of these
/// keep the order of the run.
pub(crate) fn sort<E: Placed>(entries: &mut [E]) {
    entries.sort_by(compare);
}

#[cfg(test)]
mod tests {
    use super::sort;
    use crate::ast::Pos;
    use crate::diagnostic::{Diagnostic, IncludeSite};

    fn entry(code: &'static str, range: Option<(u32, u32)>, chain: &[usize]) -> Diagnostic {
        let pos = range.map(|(start, end)| Pos {
            start_offset: start,
            end_offset: end,
            ..Pos::default()
        });
        let mut d = Diagnostic::new(code, &[], None, pos);
        d.included_by = chain
            .iter()
            .map(|&at| IncludeSite {
                file: None,
                line: 1,
                column: 1,
                start_offset: at,
                end_offset: at + 1,
            })
            .collect();
        if !chain.is_empty() {
            d.file = Some("b.crv".to_owned());
        }
        d
    }

    fn codes(entries: &[Diagnostic]) -> Vec<String> {
        entries
            .iter()
            .map(|d| {
                let pos = d.pos.map_or("-".to_owned(), |p| {
                    format!("{}:{}", p.start_offset, p.end_offset)
                });
                format!("{}@{}{}", d.code, d.included_by.len(), pos)
            })
            .collect()
    }

    #[test]
    fn orders_by_start_then_code_then_end() {
        let mut entries = vec![
            entry("b", Some((4, 9)), &[]),
            entry("a", Some((4, 6)), &[]),
            entry("b", Some((4, 5)), &[]),
            entry("z", Some((1, 1)), &[]),
        ];
        sort(&mut entries);
        assert_eq!(codes(&entries), ["z@01:1", "a@04:6", "b@04:5", "b@04:9"]);
    }

    #[test]
    fn included_entries_follow_their_include_and_its_own_entries() {
        let mut entries = vec![
            entry("a", Some((0, 3)), &[4]),
            entry("z", Some((4, 4)), &[]),
            entry("m", Some((9, 9)), &[]),
            entry("a", Some((2, 3)), &[4, 0]),
        ];
        sort(&mut entries);
        assert_eq!(codes(&entries), ["z@04:4", "a@10:3", "a@22:3", "m@09:9"]);
    }

    #[test]
    fn entries_without_a_range_come_last_in_their_file() {
        let mut entries = vec![
            entry("b", None, &[]),
            entry("a", None, &[]),
            entry("c", Some((7, 7)), &[]),
        ];
        sort(&mut entries);
        assert_eq!(codes(&entries), ["c@07:7", "a@0-", "b@0-"]);
    }
}
