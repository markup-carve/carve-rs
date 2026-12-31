//! Blank-line groups of blocks: written, reread and repaired as one unit
//! (C2-W-089).

use super::inline::report_line_ends;
use super::node::{N, children, for_each_slot, has, id};
use super::repair::SavedGroup;
use super::source_places::write_group_at_place;
use super::state::{AttributeLines, GroupCertificate, NoteRepair, WaitingSteps, Writer};
use super::{
    GroupReads, MAX_KEPT_READ_CHARS, Reads, blocks, memo, stage_b, state, take_authored_blocks,
    take_verbatim_references,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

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
    w.group_memo = memo::GroupMemo::of(nodes);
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
    // C2-W-022: a last paragraph that lost its content, or ends in a break, leaves empty lines behind.
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\n") + "\n"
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
        let at = write_group_at_place(w, doc, from, (out.is_empty(), reported), reads);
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
    w.beside_note.repair = NoteRepair::Unused;
    let at = repair_group(w, doc, from, first, reads);
    let WaitingSteps {
        plain,
        late,
        nearest,
    } = std::mem::take(&mut w.waiting);
    let group = nodes.slice(from, at).unwrap_or_else(Arr::empty);
    report_line_ends(w, group, reported);
    let refused = refused_from(w, reported);
    let first = first && !w.blank_first;
    let lint_waits = !refused && lint_or_wait(w, group, (first, reported), reads);
    take_verbatim_references(w, group, (first, reported), reads);
    let rows_lose = !refused && w.beside_note.repair == NoteRepair::Rows;
    if rows_lose {
        repair_with_candidates(w, (doc, from, group), (first, reported), reads);
    }
    if !refused_from(w, reported)
        && stage_b::keep_pending_lone(w, (doc, group, first), reported, reads)
    {
        settle_kept(w, group, (first, reported), reads);
    }
    let take_authored = if lint_waits {
        super::authored::take_authored_before_lint
    } else {
        take_authored_blocks
    };
    take_authored(w, (doc, group), (first, reported), reads);
    let waiting = WaitingSteps {
        plain,
        late,
        nearest: None,
    };
    take_waiting_steps(w, waiting, (doc, group), (first, reported), reads);
    if rows_lose && w.authored.is_some() {
        // The authored blocks have failed, so the steps leave nothing to them.
        let authored = w.authored.take();
        repair_with_candidates(w, (doc, from, group), (first, reported), reads);
        w.authored = authored;
    }
    if w.sp.losses.len() > reported
        && stage_b::keep_lost_pairs(w, (doc, group, first), reported, reads)
    {
        settle_kept(w, group, (first, reported), reads);
    }
    if let Some(nearest) = w.waiting.nearest.take().or(nearest) {
        stage_b::take_nearest(w, (doc, group, first), reported, reads, nearest);
    }
    report_terminal_cr(w, group, reported);
    report_line_ends(w, group, reported);
    w.settlement.terminal_cr = None;
    super::selected_edges::record(w, group);
    at
}

/// The lint pass of a group, or true where it waits for the authored blocks. A refused verification already charged its
/// group a diagnostic, and the lint walk would retry the same uncacheable parse, so such a group does not come here.
fn lint_or_wait<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) -> bool {
    if w.group_certificate == GroupCertificate::PlainRows {
        return false;
    }
    let waits = super::authored::lint_waits(w, group, (first, reported), reads);
    if !waits {
        super::lint_marks::finish(w, group, first, reads, w.sp.losses.len() > reported);
    }
    waits
}

/// C2-W-133: whether a loss behind `reported` is a refused verification.
fn refused_from(w: &Writer<'_>, reported: usize) -> bool {
    let losses = w.sp.losses.get(reported..).unwrap_or_default();
    (losses.iter()).any(|loss| loss.code == crate::api::DiagnosticCode::WriterRefused.as_str())
}

/// The steps that waited for the authored blocks, for a group those did not settle.
fn take_waiting_steps<'t>(
    w: &mut Writer<'t>,
    waiting: WaitingSteps<'t>,
    (doc, group): (N<'t>, Arr<'t>),
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) {
    let WaitingSteps { plain, late, .. } = waiting;
    if let Some(plain) = plain.filter(|_| w.sp.losses.len() > reported)
        && plain.settle(w, (doc, group, first), reads)
    {
        settle_kept(w, group, (first, reported), reads);
    }
    if w.sp.losses.len() > reported {
        stage_b::restore_attribute_quotes(w, (doc, group, first), reported, reads);
    }
    if let Some(note) = late.filter(|_| w.sp.losses.len() > reported)
        && stage_b::late_note(w, (doc, group, first), reads, note)
    {
        settle_kept(w, group, (first, reported), reads);
    }
    if w.sp.losses.len() > reported {
        stage_b::spell_joined_signs(w, (doc, group, first), reported, reads);
    }
}

/// C2-W-016, C2-W-117: a step that reads back but for the lone CR at the end of the group takes the losses of the
/// group back, and the CR is still lost.
fn report_terminal_cr(w: &mut Writer<'_>, group: Arr<'_>, reported: usize) {
    let Some((lost, at)) = w.settlement.terminal_cr else {
        return;
    };
    let Some(text) = super::check::last_text(group.last()).filter(|text| id(*text) == lost) else {
        return;
    };
    let losses = w.sp.losses.get(reported..).unwrap_or_default();
    if losses.iter().all(|loss| loss.node != Some(id(text))) {
        w.sp.lost.remove(id(text));
        state::lose_at(w, text, Some("value"), Some(at));
    }
}

/// C2-W-125: where the repair rows lose a node beside a text `^[`, the candidate steps repair the group from the start.
/// Their spelling stays only where it loses less.
fn repair_with_candidates<'t>(
    w: &mut Writer<'t>,
    (doc, from, group): (N<'t>, usize, Arr<'t>),
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) {
    if w.sp.losses.len() <= reported {
        return;
    }
    let settled = SavedGroup::new(w, group);
    let settled_source = group_source(w, first);
    let losses = w.sp.losses.split_off(reported);
    SavedGroup::unwritten(w).restore(w, reported, group);
    w.beside_note.repair = NoteRepair::Candidates;
    repair_group(w, doc, from, first, reads);
    w.beside_note.repair = NoteRepair::Unused;
    let waiting = std::mem::take(&mut w.waiting).plain;
    if let Some(plain) = waiting.filter(|_| w.authored.is_none())
        && plain.settle(w, (doc, group, first), reads)
    {
        settle_kept(w, group, (first, reported), reads);
    }
    w.waiting = WaitingSteps::default();
    if w.sp.losses.len() > reported {
        stage_b::spell_joined_signs(w, (doc, group, first), reported, reads);
    }
    let retried = w.sp.losses.get(reported..).unwrap_or_default();
    // A refused parse checked nothing (C2-W-133).
    let refused = retried.iter().any(|loss| loss.code == "writer-refused");
    let retried = retried.len();
    let better = !refused
        && !super::authored::differs_in_escapes(w, group)
        && (retried == 0
            || loses_less(
                w,
                group,
                (group_source(w, first), retried),
                (settled_source, losses.len()),
                reads,
            ));
    if !better {
        settled.restore(w, reported, group);
        w.sp.losses.extend(losses);
        return;
    }
    super::lint_marks::finish(w, group, first, reads, w.sp.losses.len() > reported);
}

/// Whether `retried` keeps more of `group` than `settled`, each a spelling and the count of its losses. A comparison
/// stops at its first loss, so the parses decide before the counts. Without the budget for both parses (C2-W-133) the
/// settled spelling stays.
pub(super) fn loses_less(
    w: &mut Writer<'_>,
    group: Arr<'_>,
    (retried, retried_losses): (String, usize),
    (settled, settled_losses): (String, usize),
    reads: GroupReads<'_>,
) -> bool {
    if retried == settled || !stage_b::budget_covers(w, retried.len().saturating_add(settled.len()))
    {
        return false;
    }
    let retried = (node_changes(w, group, retried, reads), retried_losses);
    retried < (node_changes(w, group, settled, reads), settled_losses)
}

/// How many nodes of `group` the parse of `source` misses or adds. Nodes are the same where their kind and their
/// strings are, so a link with another key counts as changed. A sign needs its [`stage_b::SignKey`] too.
fn node_changes(w: &mut Writer<'_>, group: Arr<'_>, source: String, reads: GroupReads<'_>) -> u64 {
    let count = |nodes: Arr<'_>, step: i64, counts: &mut HashMap<u64, i64>| {
        let mut pending = vec![nodes];
        while let Some(nodes) = pending.pop() {
            for (at, node) in nodes.iter().enumerate() {
                let mut hasher = DefaultHasher::new();
                (kind(node) as usize).hash(&mut hasher);
                node.each(&mut |name, value| {
                    if let Some(value) = value.as_str() {
                        (name, value).hash(&mut hasher);
                    }
                });
                stage_b::SignKey::of(nodes, at).hash(&mut hasher);
                *counts.entry(hasher.finish()).or_default() += step;
                for_each_slot(node, false, &mut |slot, _, _| pending.push(slot));
            }
        }
    };
    let mut counts = HashMap::new();
    count(group, 1, &mut counts);
    reads.read(w, source, |_, parsed| {
        count(children(parsed), -1, &mut counts);
    });
    counts.values().map(|count| count.unsigned_abs()).sum()
}

/// C2-W-146: a step that reads back takes the losses of its group back and gets the pair rounds of any other form.
/// C2-W-117: what its spelling still leaves out stays reported.
pub(super) fn settle_kept<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) {
    keep_standing_losses(w, reported);
    report_terminal_cr(w, group, reported);
    report_line_ends(w, group, reported);
    super::lint_marks::finish(w, group, first, reads, w.sp.losses.len() > reported);
}

/// C2-W-117: drops the losses behind `reported` that the spelling of the group does not have.
fn keep_standing_losses(w: &mut Writer<'_>, reported: usize) {
    let mut kept = HashSet::new();
    for loss in w.sp.losses.split_off(reported) {
        let stands = loss.node.is_some_and(|node| {
            w.sp.lost.contains_place(node, loss.place()) && kept.insert((node, loss.step.clone()))
        });
        if stands {
            w.sp.losses.push(loss);
        }
    }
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
        // Only a comment bridges two blocks.
        let bridged = [before, node].iter().any(|&n| kind(n) == NodeKind::Comment) && {
            if after <= end {
                after = blocks::comment_lines_end(nodes, end);
            }
            is_bridged(w, nodes, prior, end, nodes.get(after))
        };
        if !bridged && !joins_group(w, before, node) {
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
    if !w.glued.is_empty() {
        for n in w.glued.drain() {
            if w.forms.get(&n) == Some(&1) {
                w.forms.remove(&n);
            }
        }
    }
    w.lines.clear();
    w.lead = None;
    w.lead_skip = 0;
    w.bare_dot_head = None;
    w.attribute_lines = AttributeLines::default();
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
