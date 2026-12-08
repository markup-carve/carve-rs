//! The authored-source fallback: verbatim references and authored blocks taken
//! from the source a tree was read from.

use super::check::exhausted;
use super::node::{N, children, has, id, span};
use super::state::Writer;
use super::{GroupReads, blocks, node, reads_as, reset_lines, scope, written_text};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::HashSet;

/// Past this many references a group whose verbatim texts do not read back together keeps the rest from the tree.
pub(super) const MAX_VERBATIM_TRIALS: usize = 32;

/// C2-W-075, C2-W-088 (carve-js `takeVerbatimReferences`): after the rounds, which wrote every reference from the
/// tree, the group's references take their verbatim text together where the group reads back with them, and
/// otherwise one by one in document order; the others keep their spelling from the tree.
pub(super) fn take_verbatim_references<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.authored_counter_settled {
        return;
    }
    if !w.tree_refs || w.lines.is_empty() {
        return;
    }
    let references = verbatim_references(w, group);
    if references.is_empty() {
        return;
    }
    let tree = w.lines.clone();
    // With `known`, the lines of the rounds read back, so the same lines need no parse.
    let reads = |w: &mut Writer<'t>, known: bool| {
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if known && w.lines == tree {
            return true;
        }
        let text = written_text(w, group, first);
        cache.read(w, text, |w, doc| reads_as(w, group, doc))
    };
    w.tree_refs = false;
    w.tree_ref_ids.clear();
    if w.sp.losses.len() != reported {
        // C2-W-075 (carve-js `settleLosses`): a loss of the rounds is provisional where the group written with
        // every verbatim text reads back.
        if reads(w, false) {
            w.sp.losses.truncate(reported);
        } else {
            w.lines = tree;
        }
    } else if !reads(w, true) {
        w.tree_ref_ids.extend(references.iter().map(|&n| id(n)));
        for &n in references.iter().take(MAX_VERBATIM_TRIALS) {
            if exhausted(w) {
                break;
            }
            w.tree_ref_ids.remove(&id(n));
            if !reads(w, true) {
                w.tree_ref_ids.insert(id(n));
            }
        }
        if w.tree_ref_ids.len() == references.len() {
            w.lines = tree;
        } else {
            reset_lines(w);
            blocks::write_blocks(w, group, "", 0, false);
        }
    }
    w.tree_ref_ids.clear();
    w.tree_refs = true;
}

/// C2-W-075: a kind round can stop at a missing tree-spelled reference without recording a loss. If the
/// verbatim reference form reads back, it needs no reported-opener pass. The final restoration still runs after
/// the C2-W-146 pair test.
pub(super) fn take_authored_blocks<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.sp.losses.len() == reported || w.authored.is_none() || w.lines.is_empty() {
        return;
    }
    let lost: HashSet<usize> =
        w.sp.losses
            .get(reported..)
            .unwrap_or_default()
            .iter()
            .filter_map(|l| l.node)
            .collect();
    let failing = authored_leaves(group, Some(&lost));
    if failing.is_empty() {
        return;
    }
    let failing_ids: HashSet<usize> = failing.iter().map(|&n| id(n)).collect();
    let rest: Vec<N<'t>> = authored_leaves(group, None)
        .into_iter()
        .filter(|&n| !failing_ids.contains(&id(n)))
        .collect();
    let lines = w.lines.clone();
    let losses = w.sp.losses.len();
    let mut tested = None;
    if authored_reads_back(w, (group, first), &failing, &mut tested, cache)
        || authored_reads_back(w, (group, first), &rest, &mut tested, cache)
    {
        w.sp.losses.truncate(reported);
    } else {
        w.sp.losses.truncate(losses);
        w.lines = lines;
    }
    w.authored_leaves.clear();
}

/// Writes `leaves` as authored one more at a time, keeping the earlier ones, and tells whether a state reads back;
/// the lines of that state stay written.
pub(super) fn authored_reads_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    leaves: &[N<'t>],
    tested: &mut Option<Vec<String>>,
    cache: GroupReads<'_>,
) -> bool {
    let mut trials = 0;
    for &leaf in leaves {
        if trials >= MAX_VERBATIM_TRIALS {
            return false;
        }
        let Some(content) = authored_content(w, leaf) else {
            continue;
        };
        w.authored_leaves.insert(id(leaf), content);
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        // A block whose authored source is its spelling changes no byte, so the state is the one tested before.
        if tested.as_ref() == Some(&w.lines) {
            continue;
        }
        *tested = Some(w.lines.clone());
        trials += 1;
        let text = written_text(w, group, first);
        if cache.read(w, text, |w, doc| reads_as(w, group, doc)) {
            return true;
        }
    }
    false
}

/// The leaf blocks of `group` in document order that can be written as authored and hold a node of `lost` or stand
/// below one; every one for `None`.
pub(super) fn authored_leaves<'t>(group: Arr<'t>, lost: Option<&HashSet<usize>>) -> Vec<N<'t>> {
    let mut found = Vec::new();
    let mut pending: Vec<(N<'t>, bool)> = group.iter().rev().map(|n| (n, false)).collect();
    while let Some((n, below)) = pending.pop() {
        let inside = below || lost.is_none_or(|l| l.contains(&id(n)));
        if matches!(
            kind(n),
            NodeKind::Paragraph
                | NodeKind::Heading
                | NodeKind::DefinitionTerm
                | NodeKind::CellParagraph
        ) {
            if inside || lost.is_some_and(|l| holds_lost(n, l)) {
                found.push(n);
            }
            continue;
        }
        let mut kids = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| kids.extend(slot.iter()));
        pending.extend(kids.into_iter().rev().map(|k| (k, inside)));
    }
    found
}

/// Whether `block` or a node below it is one of `lost`.
pub(super) fn holds_lost(block: N<'_>, lost: &HashSet<usize>) -> bool {
    let mut pending = vec![block];
    while let Some(n) = pending.pop() {
        if lost.contains(&id(n)) {
            return true;
        }
        node::for_each_slot(n, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

/// C2-W-088: the content of a leaf block as authored, from the source: the byte range of its inline nodes, each line
/// break without the spaces before it and the container prefix behind it, and each CR before an LF dropped (C2-B-010,
/// C2-W-016, C2-W-022, C2-W-079). `None` where it cannot be cut out, and where a lone CR would end a line.
pub(super) fn authored_content(w: &Writer<'_>, leaf: N<'_>) -> Option<String> {
    let source = w.authored.as_deref()?;
    let kids = children(leaf);
    let from = span(kids.first()?)?.0;
    let to = span(kids.last()?)?.1;
    if to < from {
        return None;
    }
    let decode = |a: usize, b: usize| source.get(a..b).map(|t| t.replace("\r\n", "\n"));
    let breaks = line_breaks(kids);
    // A line break inside a node that holds no break node, as alternative text, loses the prefix of the break before.
    let mut prefix = breaks
        .first()
        .and_then(|&b| break_parts(b, &decode))
        .map(|(_, p, _, _)| p)
        .unwrap_or_default();
    let mut text = String::new();
    let mut at = from;
    for &b in &breaks {
        append_authored_break(b, to, &mut at, &mut prefix, &mut text, &decode)?;
    }
    text.push_str(&without_prefixes(&decode(at, to)?, &prefix));
    (!ends_line_in_lone_cr(&text)).then(|| trim_line_edges(&text))
}

/// C2-W-022, C2-W-024, C2-I-002: a line feed inside a node, as in a code span or a wrapped label, ends no line with
/// blanks and starts none with them; one blank stays behind an odd run of backslashes, the hard-break spelling.
pub(super) fn trim_line_edges(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split('\n').peekable();
    let mut first = true;
    while let Some(mut line) = lines.next() {
        if !first {
            out.push('\n');
            line = line.trim_start_matches([' ', '\t']);
        }
        first = false;
        if lines.peek().is_none() {
            out.push_str(line);
            break;
        }
        let core = line.trim_end_matches([' ', '\t']);
        out.push_str(core);
        let slashes = core.len() - core.trim_end_matches('\\').len();
        if core.len() < line.len() && slashes % 2 == 1 {
            out.push(' ');
        }
    }
    out
}

/// Adds a line break's authored spelling, including a terminal hard break with no LF (C2-W-079).
pub(super) fn append_authored_break(
    b: N<'_>,
    to: usize,
    at: &mut usize,
    prefix: &mut String,
    text: &mut String,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<()> {
    let (start, end) = span(b)?;
    if start < *at {
        return None;
    }
    let spelled = decode(start, end)?;
    if !spelled.contains('\n') && end != to {
        return None;
    }
    text.push_str(&without_prefixes(&decode(*at, start)?, prefix));
    if let Some((head, next)) = spelled.split_once('\n') {
        text.push_str(head.trim_end_matches([' ', '\t', '\r']));
        text.push('\n');
        *prefix = next.to_string();
    } else {
        text.push_str(&spelled);
    }
    *at = end;
    Some(())
}

/// The soft and hard breaks below `nodes`, in document order.
pub(super) fn line_breaks<'t>(nodes: Arr<'t>) -> Vec<N<'t>> {
    let mut breaks = Vec::new();
    let mut pending: Vec<N<'t>> = nodes.iter().rev().collect();
    while let Some(n) = pending.pop() {
        if matches!(kind(n), NodeKind::SoftBreak | NodeKind::HardBreak) {
            breaks.push(n);
        }
        let mut below = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| below.extend(slot.iter()));
        pending.extend(below.into_iter().rev());
    }
    breaks
}

/// The authored line break `n`: its line up to the line end without blanks, the container prefix behind it, and its
/// byte range.
pub(super) fn break_parts(
    n: N<'_>,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<(String, String, usize, usize)> {
    let (start, end) = span(n)?;
    let spelled = decode(start, end)?;
    let cut = spelled.find('\n')?;
    Some((
        spelled
            .get(..cut)?
            .trim_end_matches([' ', '\t', '\r'])
            .to_string(),
        spelled.get(cut + 1..)?.to_string(),
        start,
        end,
    ))
}

/// C2-W-016: a lone CR at the end of a written line has no spelling.
pub(super) fn ends_line_in_lone_cr(text: &str) -> bool {
    text.match_indices('\r').any(|(i, _)| {
        text.get(i + 1..)
            .unwrap_or_default()
            .trim_start_matches([' ', '\t'])
            .chars()
            .next()
            .is_none_or(|c| c == '\n')
    })
}

/// `text` with `prefix` taken off each line after the first that holds it; a lazy line keeps its spelling.
pub(super) fn without_prefixes(text: &str, prefix: &str) -> String {
    if prefix.is_empty() || !text.contains('\n') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push('\n');
            out.push_str(line.strip_prefix(prefix).unwrap_or(line));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The references of `group` whose sidecar records their verbatim text, in document order.
pub(super) fn verbatim_references<'t>(w: &Writer<'t>, group: Arr<'t>) -> Vec<N<'t>> {
    let mut references = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(n) = pending.pop() {
        if has(n, "key") && w.fact(n).is_some_and(|f| f.raw_ref.is_some()) {
            references.push(n);
        }
        node::for_each_slot(n, false, &mut |kids, _, _| pending.extend(kids.iter()));
    }
    references.sort_by_key(|&n| span(n).map_or(usize::MAX, |(s, _)| s));
    references
}

/// C2-B-085: the first definition of a term wins.
pub(super) fn read_abbreviations(doc: V<'_>) -> scope::Terms {
    let mut seen = HashSet::new();
    let mut terms = Vec::new();
    for c in children(doc) {
        if kind(c) != NodeKind::AbbreviationDef {
            continue;
        }
        let key = node::s(c, "key").unwrap_or("").to_string();
        if seen.insert(key.clone()) {
            terms.push((key, node::s(c, "expansion").unwrap_or("").to_string()));
        }
    }
    terms.sort_by(|a: &(String, String), b| a.0.cmp(&b.0));
    std::sync::Arc::new(terms)
}
