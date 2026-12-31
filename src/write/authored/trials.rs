//! The trials that write the blocks of a group as authored, one more at a time.

use super::super::authored_titles::{OmittedTitles, Readback};
use super::super::compare::count_read;
use super::super::node::{N, id};
use super::super::state::Writer;
use super::super::{GroupReads, blocks, group_source, reset_lines};
use super::failed_caption::{caption_leaf, misreads_caption};
use super::{MAX_VERBATIM_TRIALS, authored_content};
use crate::view::Arr;

/// Writes `leaves` as authored one more at a time, keeping the earlier ones, and tells whether a state reads back;
/// the lines of that state stay written.
pub(super) fn authored_reads_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    leaves: &[N<'t>],
    tested: &mut Option<Vec<String>>,
    cache: GroupReads<'_>,
    titles: &OmittedTitles<'t>,
) -> bool {
    let mut contents = AuthoredContents {
        rest: leaves.iter(),
        read: Vec::new(),
    };
    let mut trials = 0;
    // No trial before the one of a misread caption reads back, so that one is the first.
    let mut kept = trials_before_caption(w, (group, first), leaves, cache);
    let mut step = 1;
    loop {
        if trials >= MAX_VERBATIM_TRIALS {
            return false;
        }
        let leaves = contents.first(w, kept + step);
        let end = leaves.len();
        if end <= kept {
            return false;
        }
        write_authored(w, group, leaves, end);
        // A block whose authored source is its spelling changes no byte, so the state is the one tested before. Each
        // such state doubles the step, so that a long group is not written once for each of its blocks.
        if tested.as_ref() == Some(&w.lines) {
            kept = end;
            step *= 2;
            continue;
        }
        kept = first_changed(w, group, leaves, (kept, end), tested.as_ref());
        step = 1;
        *tested = Some(w.lines.clone());
        trials += 1;
        let text = group_source(w, first);
        if titles.read(w, group, text, cache) == Readback::Equal {
            return true;
        }
    }
}

/// How many of `leaves` stand before the caption of the group, where the group as written misreads that caption and each
/// leaf is in reach of a trial. The reads that this saves stay part of the work budget (C2-W-133).
fn trials_before_caption(
    w: &mut Writer<'_>,
    (group, first): (Arr<'_>, bool),
    leaves: &[N<'_>],
    cache: GroupReads<'_>,
) -> usize {
    let before = leaves.len().saturating_sub(1);
    let last = leaves.last().map(|leaf| id(*leaf));
    let is_misread = (1..MAX_VERBATIM_TRIALS).contains(&before)
        && last == caption_leaf(group)
        && misreads_caption(w, (group, first), cache)
        && leaves
            .iter()
            .all(|leaf| authored_content(w, *leaf).is_some());
    if !is_misread {
        return 0;
    }
    let source = group_source(w, first);
    for _ in 0..before {
        count_read(w, &source);
    }
    before
}

/// The authored contents of the blocks that have one. Each costs a scan of its line, so they are read as the trials
/// need them.
struct AuthoredContents<'l, 't> {
    rest: std::slice::Iter<'l, N<'t>>,
    read: Vec<(usize, String)>,
}

impl AuthoredContents<'_, '_> {
    /// The first `count` contents, or all where there are fewer.
    fn first(&mut self, w: &Writer<'_>, count: usize) -> &[(usize, String)] {
        let missing = count.saturating_sub(self.read.len());
        let next = self
            .rest
            .by_ref()
            .filter_map(|&leaf| Some((id(leaf), authored_content(w, leaf)?)))
            .take(missing);
        self.read.extend(next);
        self.read.get(..count).unwrap_or(&self.read)
    }
}

/// Writes `group` with the first `count` of the `leaves` as authored.
fn write_authored<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    leaves: &[(usize, String)],
    count: usize,
) {
    for (at, (leaf, content)) in leaves.iter().enumerate() {
        if at >= count {
            w.authored_leaves.contents.remove(leaf);
        } else if !w.authored_leaves.contents.contains_key(leaf) {
            w.authored_leaves.contents.insert(*leaf, content.clone());
        }
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
}

/// The least count of authored `leaves` whose lines differ from `tested`, where `same` of them do not and `end` of
/// them, which are written, do. The lines of that count stay written.
fn first_changed<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    leaves: &[(usize, String)],
    (mut same, mut end): (usize, usize),
    tested: Option<&Vec<String>>,
) -> usize {
    let mut written = end;
    while same + 1 < end {
        written = usize::midpoint(same, end);
        write_authored(w, group, leaves, written);
        if tested == Some(&w.lines) {
            same = written;
        } else {
            end = written;
        }
    }
    if written != end {
        write_authored(w, group, leaves, end);
    }
    end
}
