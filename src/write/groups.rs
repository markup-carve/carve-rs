//! Blank-line groups of blocks: written, reread and repaired as one unit
//! (C2-W-089).

#[cfg(test)]
use super::PAIR_SCANS;
use super::node::{N, children, has, id};
use super::state::{GroupCertificate, Writer};
use super::{
    GroupReads, MAX_KEPT_READ_CHARS, Reads, blocks, memo, node_ids, pairs, stage_b, state,
    take_authored_blocks, take_verbatim_references,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;

pub(super) fn last_block<'t>(
    nodes: Arr<'t>,
    from: usize,
    to: usize,
    list: Option<N<'t>>,
) -> Option<N<'t>> {
    nodes
        .slice(from, to)
        .and_then(|g| g.iter().rev().find(|n| kind(n) != NodeKind::Comment))
        .or(list)
}

pub(super) fn write_document<'t>(w: &mut Writer<'t>, doc: N<'t>) -> String {
    let nodes = children(doc);
    w.leading_frontmatter = nodes
        .iter()
        .next()
        .filter(|n| kind(*n) == NodeKind::Frontmatter && !has(*n, "attrs") && !has(*n, "lang"))
        .map(id);
    w.top_blocks = nodes.iter().map(id).collect();
    (w.below_list, w.indented) = blocks::below_list(w, nodes);
    let mut out: Vec<String> = Vec::new();
    let mut before: Option<N<'t>> = None;
    let mut list: Option<N<'t>> = None;
    let mut at = 0;
    while at < nodes.len() {
        // The passes of a group write the same texts again, and so do groups of the same content: the groups read
        // through one cache, and each group may add up to the bound to it.
        let kept = typed_arena::Arena::new();
        let kept_reads = Reads::default();
        let reads = GroupReads {
            kept: &kept,
            reads: &kept_reads,
        };
        while at < nodes.len() && kept_reads.chars.get() <= MAX_KEPT_READ_CHARS {
            at = write_group(w, doc, at, (&mut out, &mut before, &mut list), reads);
        }
    }
    if out.is_empty() {
        "\n".into()
    } else {
        out.join("\n") + "\n"
    }
}

/// Writes the group that starts at `from` onto `out`, and returns where the next group starts.
pub(super) fn write_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    (out, before, list): (&mut Vec<String>, &mut Option<N<'t>>, &mut Option<N<'t>>),
    reads: GroupReads<'_>,
) -> usize {
    let nodes = children(doc);
    reads.reads.base.set(reads.reads.chars.get());
    let reported = w.sp.losses.len();
    let pending = (group_end(w, nodes, from) == from + 1)
        .then(|| memo::pending(w, nodes, from, out.is_empty()))
        .flatten();
    let memo = std::mem::take(&mut w.group_memo);
    let taken = pending.as_ref().is_some_and(|p| memo.take(w, p));
    w.group_memo = memo;
    let at = if taken {
        from + 1
    } else {
        let at = write_group_rounds(w, doc, from, out.is_empty(), reported, reads);
        if let Some(p) = pending {
            let mut memo = std::mem::take(&mut w.group_memo);
            memo.keep(w, p, at, from);
            w.group_memo = memo;
        }
        at
    };
    if w.lines.is_empty() {
        return at;
    }
    if out.is_empty() && w.blank_first {
        out.push(String::new());
    }
    let blanks = match (*before, nodes.get(from)) {
        (Some(b), Some(n)) => blocks::blank_lines_between(w, b, *list, n, false),
        _ => 0,
    };
    // A document that starts with an empty block keeps its leading line in
    // addition to the separator to the next sibling (C2-W-017).
    let blanks = blanks
        + usize::from(blanks > 0 && out.len() == 1 && out.first().is_some_and(String::is_empty));
    out.extend(std::iter::repeat_n(String::new(), blanks));
    w.written_chars += blanks + w.lines.iter().map(|l| l.len() + 1).sum::<usize>();
    out.append(&mut w.lines);
    *before = at.checked_sub(1).and_then(|i| nodes.get(i));
    *list = last_block(nodes, from, at, *list);
    at
}

/// The rounds of the group at `from`, the C2-W-146 pair rounds, the verbatim references and the authored blocks.
pub(super) fn write_group_rounds<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    reported: usize,
    reads: GroupReads<'_>,
) -> usize {
    let nodes = children(doc);
    let mut at = repair_group(w, doc, from, first, reads);
    let mut deferred = w.deferred_kind_rescue.take();
    // C2-W-146: test the written text with the five pair rules and `unattached-caption`, and reparse each escape round.
    for _ in 0..16 {
        if w.group_certificate == GroupCertificate::PlainRows {
            break;
        }
        #[cfg(test)]
        PAIR_SCANS.with(|count| count.set(count.get() + 1));
        let asked = pairs::asked(w, nodes.slice(from, at).unwrap_or_else(Arr::empty));
        if asked.is_empty() {
            break;
        }
        let saved_lines = w.lines.clone();
        // Only the group's entries: a copy of the whole map made a document of many groups quadratic.
        let saved_escapes = group_escapes(w, nodes.slice(from, at).unwrap_or_else(Arr::empty));
        let saved_losses = w.sp.losses.len();
        pairs::apply(w, &asked);
        let next = repair_group(w, doc, from, first, reads);
        if w.sp.losses.len() > saved_losses {
            let group = nodes.slice(from, at.max(next)).unwrap_or_else(Arr::empty);
            for n in &group_ids(w, group) {
                w.sp.escapes.remove(n);
            }
            w.sp.escapes.extend(saved_escapes);
            w.lines = saved_lines;
            w.sp.losses.truncate(saved_losses);
            break;
        }
        at = next;
        deferred = w.deferred_kind_rescue.take();
    }
    let group = nodes.slice(from, at).unwrap_or_else(Arr::empty);
    take_verbatim_references(w, group, (first, reported), reads);
    take_authored_blocks(w, group, (first, reported), reads);
    if let Some(rescue) = deferred.filter(|_| w.sp.losses.len() > reported)
        && stage_b::deferred_kind_rescue(w, (doc, group, first), reads, rescue)
    {
        w.sp.losses.truncate(reported);
    }
    at
}

/// Whether `node` is written into one group with the block `before` above it.
pub(super) fn joins_group(w: &mut Writer<'_>, before: V<'_>, node: V<'_>) -> bool {
    if kind(node) == NodeKind::Paragraph {
        // C2-W-154: the paragraph below the container reads back only in its context, and one without a
        // spelling is reported alone.
        return w
            .below_list
            .get(&id(node))
            .map_or(kind(before) == NodeKind::DefinitionList, |b| {
                *b != state::Below::Unspellable
            });
    }
    kind(node) == NodeKind::Comment
        && blocks::blank_lines_between(w, before, None, node, false) == 0
}

/// `prior` is the last block of the group before `at` that is no comment, and `following` the block behind the
/// comment lines after `at`.
pub(super) fn is_bridged<'a>(
    w: &Writer<'_>,
    nodes: Arr<'a>,
    prior: Option<V<'a>>,
    at: usize,
    following: Option<V<'a>>,
) -> bool {
    let Some(prior) = prior else {
        return false;
    };
    if !matches!(
        kind(prior),
        NodeKind::List | NodeKind::DefinitionList | NodeKind::Footnote
    ) {
        return false;
    }
    let node = nodes.get(at);
    let following = if node.is_some_and(|n| kind(n) == NodeKind::Comment) {
        following
    } else {
        node
    };
    !blocks::following_attributes(w, following).is_empty()
}

pub(super) fn group_end(w: &mut Writer<'_>, nodes: Arr<'_>, from: usize) -> usize {
    let mut end = from + 1;
    // Kept as the group grows, so a run of comments is walked once rather than once per comment.
    let mut prior = nodes.get(from).filter(|n| kind(*n) != NodeKind::Comment);
    let mut after = 0;
    while let (Some(before), Some(node)) = (nodes.get(end - 1), nodes.get(end)) {
        if after <= end {
            after = blocks::comment_lines_end(nodes, end);
        }
        let bridged = is_bridged(w, nodes, prior, end, nodes.get(after));
        let hoisted = kind(node) == NodeKind::Comment && bridged;
        let belongs = kind(before) == NodeKind::Comment && bridged;
        if !hoisted && !belongs && !joins_group(w, before, node) {
            break;
        }
        if kind(node) != NodeKind::Comment {
            prior = Some(node);
        }
        end += 1;
    }
    end
}

pub(super) fn reset_lines(w: &mut Writer<'_>) {
    // The glue depends on the form of the node before, so the next write decides it again (carve#6420).
    for n in w.glued.drain() {
        if w.forms.get(&n) == Some(&1) {
            w.forms.remove(&n);
        }
    }
    w.lines.clear();
    w.lead = None;
    w.lead_skip = 0;
    w.bare_dot_head = None;
    w.prewritten = None;
    w.clear_starts();
    w.raw_refs.clear();
}

/// C2-W-075: a pass settles the group where it reports no loss, or only the loss of a node with no spelling
/// whose content reads back (C2-A-175).
pub(super) fn group_source(w: &Writer<'_>, first: bool) -> String {
    let mut src = String::with_capacity(w.lines.iter().map(|l| l.len() + 1).sum::<usize>() + 1);
    if !first {
        src.push('\n');
    }
    for line in &w.lines {
        src.push_str(line);
        src.push('\n');
    }
    src
}

pub(super) fn repair_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    reads: GroupReads<'_>,
) -> usize {
    stage_b::repair_group(w, doc, from, first, reads)
}

pub(super) fn group_ids(w: &Writer<'_>, group: Arr<'_>) -> Vec<usize> {
    let mut ids = Vec::new();
    for node in group {
        node_ids(node, &mut ids);
    }
    let stand_ins: Vec<usize> = ids
        .iter()
        .filter_map(|n| w.stand_ins.get(n))
        .flat_map(|roles| roles.values().map(|n| id(*n)))
        .collect();
    ids.extend(stand_ins);
    ids
}

pub(super) fn group_escapes(w: &Writer<'_>, group: Arr<'_>) -> Vec<(usize, Vec<usize>)> {
    if w.sp.escapes.is_empty() {
        return Vec::new();
    }
    group_ids(w, group)
        .iter()
        .filter_map(|n| w.sp.escapes.get(n).map(|e| (*n, e.clone())))
        .collect()
}
