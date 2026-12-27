//! C2-N-098: the note labels of the Markdown export that GFM does not read as a label of their own.

use super::common::strip_bidi;
use std::collections::HashSet;

const LONGEST_LABEL: usize = 999;

#[derive(Default)]
struct Split {
    /// The places of the labels that do not stay.
    others: Vec<usize>,
    /// What stands between `note` and `_1` in the labels that stay: nothing or a number.
    series: HashSet<String>,
}

impl Split {
    fn of<'l>(labels: impl Iterator<Item = &'l str>) -> Self {
        let mut split = Self::default();
        let mut kept = HashSet::new();
        for (at, label) in labels.enumerate() {
            let folded = label.to_lowercase().to_uppercase();
            if !is_readable(label) || kept.contains(&folded) {
                split.others.push(at);
                continue;
            }
            if let Some(series) = series_of(&folded) {
                split.series.insert(series.to_string());
            }
            kept.insert(folded);
        }
        split
    }
}

/// Whether [`replace`] changes one of the labels, in any order of them.
pub(super) fn replaces<'l>(labels: impl Iterator<Item = &'l str>) -> bool {
    !Split::of(labels).others.is_empty()
}

/// Writes `note_1`, `note_2` and so on for each label that GFM does not read as Carve does, and for the later one of two
/// that differ only in case (C2-I-079). The labels stand in the order in which the notes take them.
pub(super) fn replace(labels: &mut [String]) {
    let split = Split::of(labels.iter().map(String::as_str));
    // No label that stays starts like a generated one, so none equals it or the id `note_1-2` GFM gives its second
    // reference.
    let mut series = String::new();
    let mut next = 2;
    while split.series.contains(&series) {
        series = next.to_string();
        next += 1;
    }
    for (count, at) in split.others.into_iter().enumerate() {
        if let Some(label) = labels.get_mut(at) {
            *label = format!("note{series}_{}", count + 1);
        }
    }
}

/// Whether GFM reads the label, and the export writes all of it.
fn is_readable(label: &str) -> bool {
    let unreadable = |c: char| {
        matches!(
            c,
            ' ' | '\t' | '\r' | '\n' | '[' | ']' | '\\' | '`' | '&' | '<' | '>' | '\u{7f}'
                ..='\u{9f}'
        )
    };
    !label.is_empty()
        && !label.contains(unreadable)
        && label.chars().nth(LONGEST_LABEL).is_none()
        && strip_bidi(label) == label
}

/// The number between `NOTE` and `_` of a folded label that starts like a generated one.
fn series_of(folded: &str) -> Option<&str> {
    let (series, count) = folded.strip_prefix("NOTE")?.split_once('_')?;
    (series.bytes().all(|b| b.is_ascii_digit()) && count.starts_with(|c: char| c.is_ascii_digit()))
        .then_some(series)
}
