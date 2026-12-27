//! A no-break space and a CR at a line end, neither of which has a spelling there.

use super::edges::{self, Ahead};
use super::place;
use super::{Arr, IN_CELL, N, NodeKind, V, Writer, id, kind, lose, text, writes_no_content};
use crate::write::node::{attrs, descendants, is};
use crate::write::read_form::report_split_tables;
use crate::write::state::lose_at;
use crate::write::table::report_rowless_tables;
use std::collections::HashSet;

const UNSPELLED_SPACE: &str = "\u{a0}";

fn unspelled_space(w: &mut Writer<'_>, node: V<'_>) -> String {
    w.sources.line_ends.insert(id(node));
    lose(w, node, None);
    UNSPELLED_SPACE.into()
}

/// C2-W-016, C2-W-022: `nodes[at]` is a no-break space, and only a CR stands between it and the line end, where the CR
/// has no spelling, so the space ends the line. In a cell the closing pipe follows the CR.
pub(super) fn loses_last_cr(nodes: &[N<'_>], at: usize, flags: u32) -> bool {
    flags & IN_CELL == 0
        && is(nodes.get(at).copied(), NodeKind::NonBreakingSpace)
        && nodes.get(at + 1).is_some_and(|&cr| {
            kind(cr) == NodeKind::Text && text(cr).trim_matches([' ', '\t']) == "\r"
        })
}

/// The form of a no-break space that ends its line, or of the CR behind one, where `nodes[at]` is either. The line can
/// go on or end outside `nodes`, which [`enter_unmarked`] tells.
pub(super) fn line_end_space(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    at: usize,
    flags: u32,
) -> Option<String> {
    let &node = nodes.get(at)?;
    match kind(node) {
        NodeKind::NonBreakingSpace
            if ends_line(w, nodes, at + 1, flags)
                || (loses_last_cr(nodes, at, flags) && ends_line(w, nodes, at + 2, flags)) =>
        {
            Some(unspelled_space(w, node))
        }
        NodeKind::Text
            if at > 0
                && loses_last_cr(nodes, at - 1, flags)
                && ends_line(w, nodes, at + 1, flags) =>
        {
            Some(lost_cr(w, node))
        }
        _ => None,
    }
}

/// Whether the line ends before anything that `nodes` give from `at` on. A soft break of a cell is a space (C2-L-035), so
/// only the end of the cell ends its line.
fn ends_line(w: &mut Writer<'_>, nodes: &[N<'_>], at: usize, flags: u32) -> bool {
    let nodes = nodes.get(at..).unwrap_or_default();
    if flags & IN_CELL == 0 && starts_with_line_end(w, nodes) {
        return true;
    }
    match edges::ahead(w, nodes) {
        Ahead::Node(node) if kind(node) != NodeKind::SoftBreak => false,
        Ahead::Node(_) if flags & IN_CELL != 0 => {
            w.sources.line_ends_behind.list && nodes.iter().all(|node| writes_no_content(*node))
        }
        Ahead::Node(_) => true,
        Ahead::Mark => false,
        Ahead::End => w.sources.line_ends_behind.list,
    }
}

/// Whether `nodes` write a line end before anything else but blanks and one CR, which belongs to that line end (C2-W-016,
/// C2-W-022). It can stand in the value of a text.
fn starts_with_line_end(w: &mut Writer<'_>, nodes: &[N<'_>]) -> bool {
    let mut behind_cr = false;
    let found = first_line_end(w, &mut nodes.iter().copied(), &mut behind_cr);
    found.unwrap_or(behind_cr && w.sources.line_ends_behind.list)
}

/// [`starts_with_line_end`] of the nodes up to the first that tells, or None where they write only blanks and a CR.
fn first_line_end(
    w: &mut Writer<'_>,
    nodes: &mut dyn Iterator<Item = V<'_>>,
    behind_cr: &mut bool,
) -> Option<bool> {
    for node in nodes {
        if let Some(content) = place::content(w, node) {
            let found = first_line_end(w, &mut content.iter(), behind_cr);
            if found.is_some() {
                return found;
            }
            continue;
        }
        if edges::empty_wrapper(node) {
            continue;
        }
        if kind(node) != NodeKind::Text {
            return Some(*behind_cr && kind(node) == NodeKind::SoftBreak);
        }
        let mut rest = text(node).trim_start_matches([' ', '\t']);
        if let Some(behind) = rest.strip_prefix('\r').filter(|_| !*behind_cr) {
            *behind_cr = true;
            rest = behind;
        }
        if !rest.is_empty() || attrs(node).is_some() {
            return Some(rest.starts_with('\n'));
        }
    }
    None
}

/// C2-A-175, C2-X-023: `nodes[at]` is about to be written. Where it is written as its content with no mark around it,
/// what stands behind it decides whether a no-break space at the end of that content ends a line.
pub(super) fn enter_unmarked(w: &mut Writer<'_>, nodes: &[N<'_>], at: usize, flags: u32) {
    let Some(&node) = nodes.get(at) else { return };
    w.sources.line_ends_behind.next =
        matches!(kind(node), NodeKind::SmallCaps | NodeKind::InlineExtension)
            && edges::ends_in_space(w, node)
            && ends_line(w, nodes, at + 1, flags);
}

/// Whether a line ends behind the inline list that is being written, and behind the one that is written next.
#[derive(Clone, Copy, Default)]
pub struct LineEndsBehind {
    list: bool,
    pub(super) next: bool,
}

impl LineEndsBehind {
    /// Starts a list, and gives the state to restore behind it.
    pub(super) fn enter(&mut self) -> Self {
        let next = std::mem::take(&mut self.next);
        Self {
            list: std::mem::replace(&mut self.list, next),
            next: false,
        }
    }
}

fn lost_cr(w: &mut Writer<'_>, node: V<'_>) -> String {
    w.sources.line_ends.insert(id(node));
    lose(w, node, Some("value"));
    String::new()
}

/// `nodes` as their spelling reads back: without the text of each CR that [`line_end_space`] left out, and with text for
/// the no-break space that ends a line. An empty text that joins one of them has no part in the source.
pub(in crate::write) fn with_read_line_ends<'n, 't>(
    w: &mut Writer<'t>,
    nodes: &'n [N<'t>],
) -> std::borrow::Cow<'n, [N<'t>]> {
    let ends = |w: &Writer<'t>, node: N<'t>| w.sources.line_ends.contains(&id(node));
    if w.sources.line_ends.is_empty() || !nodes.iter().any(|&node| ends(w, node)) {
        return nodes.into();
    }
    let is_text = |node: N<'t>| kind(node) == NodeKind::Text && attrs(node).is_none();
    let mut read = Vec::with_capacity(nodes.len());
    // Texts and line ends that follow each other are one text in the source.
    let joins = |w: &Writer<'t>, node: N<'t>| is_text(node) || ends(w, node);
    let runs: Vec<_> = nodes
        .chunk_by(|a, b| joins(w, *a) && joins(w, *b))
        .collect();
    for run in runs {
        let has_end = run.iter().any(|&node| ends(w, node));
        for &node in run {
            if !ends(w, node) {
                if !has_end || !is_text(node) || !text(node).is_empty() {
                    read.push(node);
                }
            } else if kind(node) == NodeKind::NonBreakingSpace {
                let space = w.stand_in(node, "line-end", UNSPELLED_SPACE);
                w.sources.read_ends.insert(id(space));
                read.push(space);
            }
        }
    }
    read.into()
}

/// C2-W-117: a candidate that reads back takes the losses of its `group` back, all behind `reported`. The line ends and
/// the blanks it lost are lost in every spelling, so they are reported again.
pub(in crate::write) fn report_line_ends(w: &mut Writer<'_>, group: Arr<'_>, reported: usize) {
    let sources = &w.sources;
    let has_unread_place = !sources.line_ends.is_empty()
        || !sources.unread.is_empty()
        || !sources.cell_blanks.is_empty();
    let has_table = !sources.split_tables.is_empty() || !sources.rowless_tables.is_empty();
    if !has_unread_place && !has_table {
        return;
    }
    let mut nodes = Vec::new();
    for node in group {
        descendants(node, &mut nodes);
    }
    let delimited = nodes_of_delimited_tables(w, &nodes);
    let known: HashSet<_> =
        w.sp.losses
            .get(reported..)
            .unwrap_or_default()
            .iter()
            .filter_map(|loss| Some((loss.node?, loss.place().map(str::to_string))))
            .collect();
    for node in nodes {
        let blank =
            (w.sources.cell_blanks.get(&id(node))).filter(|_| !delimited.contains(&id(node)));
        let unread = w.sources.unread.get(&id(node)).or(blank).copied();
        let is_never_read = unread.is_some() || w.sources.line_ends.contains(&id(node));
        if !is_never_read || kind(node) == NodeKind::Comment {
            continue;
        }
        // An empty text is lost as a node.
        let is_empty = unread == Some(None) && text(node).is_empty();
        let field = (kind(node) == NodeKind::Text && !is_empty).then_some("value");
        if known.contains(&(id(node), None)) || known.contains(&(id(node), field.map(Into::into))) {
            continue;
        }
        w.sp.lost.remove_place(id(node), None);
        w.sp.lost.remove_place(id(node), field);
        lose_at(w, node, field, unread.flatten());
    }
    report_split_tables(w, group, reported);
    report_rowless_tables(w, group, reported);
}

/// C2-W-066: a delimited table keeps the blanks that a pipe table loses, whichever was written first.
fn nodes_of_delimited_tables(w: &Writer<'_>, nodes: &[V<'_>]) -> HashSet<usize> {
    let mut below = Vec::new();
    for node in nodes {
        if w.sources.delimited_tables.contains(&id(*node)) {
            descendants(*node, &mut below);
        }
    }
    below.into_iter().map(id).collect()
}

/// C2-W-022: no space or tab at the end of a line, except one an odd run of backslashes escapes.
pub(super) fn trim_line_ends(raw: &str) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = raw.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    for (i, line) in lines.iter().enumerate() {
        if i == last {
            out.push_str(line);
            break;
        }
        let b = line.as_bytes();
        let mut cut = b.len();
        while cut > 0 && matches!(b.get(cut - 1), Some(b' ' | b'\t')) {
            cut -= 1;
        }
        let mut slashes = 0;
        while cut > slashes && b.get(cut - 1 - slashes) == Some(&b'\\') {
            slashes += 1;
        }
        if slashes % 2 == 1 && b.get(cut) == Some(&b' ') {
            cut += 1;
        }
        out.push_str(line.get(..cut).unwrap_or(""));
        out.push('\n');
    }
    out
}
