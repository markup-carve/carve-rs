//! The bounded C2-W-088 group procedure. Candidate state is local to one group;
//! each parse is charged to the enclosing writer's document budget.

use super::check::Check;
use super::node::{N, children, id, text, ty};
use super::state::Writer;
use super::{
    GroupCertificate, GroupReads, Reads, Round, SavedGroup, blocks, compare_group,
    escape_kinds, group_end, group_source, refuse_repair,
    report_unread, reset_lines,
};
use crate::view::Arr;
use std::collections::{HashMap, HashSet};

pub(super) fn repair_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    reads: GroupReads<'_>,
) -> usize {
    let before = w.sp.losses.len();
    let end = repair_group_stage_b(w, doc, from, first, reads);
    let group = children(doc).slice(from, end).unwrap_or_else(Arr::empty);
    narrow_losses(w, group, before);
    end
}

fn repair_group_stage_b<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    _reads: GroupReads<'_>,
) -> usize {
    w.authored_counter_settled = false;
    w.group_certificate = GroupCertificate::None;
    w.bracket_kind_reported = false;
    w.reported_openers.clear();
    w.reported_stars.clear();
    w.kept_trials.clear();
    w.kind_failed = false;
    w.kind_keys_only = false;
    w.kind_escapes = true;
    w.closer_kinds = false;
    w.report_behind = true;
    let end = group_end(w, children(doc), from);
    let group = children(doc).slice(from, end).unwrap_or_else(Arr::empty);
    let arena = typed_arena::Arena::new();
    let reads = Reads::default();
    let mut round = Round {
        chunks: &arena,
        reads: &reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
    };
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if w.lines.is_empty() || !may_parse(w, group, first) {
        return end;
    }
    let mut bare = compare_group(w, doc, group, first, &mut round);
    if !round.equal && !bare.forms.is_empty() {
        for node in &bare.forms {
            w.add_form(id(*node));
        }
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if !may_parse(w, group, first) {
            return end;
        }
        bare = compare_group(w, doc, group, first, &mut round);
    }
    trace(w, first, "bare", round.equal, &bare);
    if round.equal {
        return end;
    }
    move_case_eight_openers(&mut bare);
    let original = SavedGroup::new(w, group);
    let original_losses = w.sp.losses.len();
    if !bare.constructs.is_empty() {
        for (node, at) in bare.behind.clone() {
            bare.drop_escapes(node, at);
        }
        let holders: HashSet<_> = bare.constructs.iter().map(|(node, _)| id(*node)).collect();
        for (node, at) in bare.before_node.clone() {
            if holders.contains(&id(node)) { bare.drop_escapes(id(node), at); }
        }
    }
    super::check::drop_early_trials(&mut bare);
    repair_bracket_content(w, &mut bare, group);
    repair_nested_closers(w, &mut bare, group);
    repair_before_siblings(w, &mut bare, group);
    let direct = bare.escapes.clone();
    let reported = bare.constructs.clone();
    let kinds: HashSet<_> = reported.iter().map(|(node, at)| (id(*node), *at)).collect();
    for (node, at) in &direct {
        let task_kind = bare.boxed.is_some() && text(*node).as_bytes().get(*at) == Some(&b'[');
        if !kinds.contains(&(id(*node), *at)) && !task_kind {
            bare.closers.insert((id(*node), *at));
        }
    }
    escape_kinds(w, &mut bare, group);
    repair_bracket_content(w, &mut bare, group);
    repair_nested_closers(w, &mut bare, group);
    trace(w, first, "candidate", false, &bare);
    apply_candidate(w, &bare);
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return end;
    }
    let verified = compare_group(w, doc, group, first, &mut round);
    trace(w, first, "bulk", round.equal, &verified);
    if round.equal {
        return end;
    }
    let bulk = SavedGroup::new(w, group);
    let bulk_losses = w.sp.losses.len();
    original.restore(w, original_losses, group);
    // Rebuild this candidate from the bare state, retaining only reported
    // opener positions and repairs that do not originate from bulk kinds.
    let mut offsets = HashSet::new();
    for (node, at) in reported
        .iter()
        .chain(verified.constructs.iter())
        .chain(direct.iter())
        .chain(verified.escapes.iter())
    {
        if offsets.insert((id(*node), *at)) {
            w.add_escape(*node, *at);
        }
    }
    for node in bare.forms.iter().chain(verified.forms.iter()) {
        w.add_form(id(*node));
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return end;
    }
    let fallback = compare_group(w, doc, group, first, &mut round);
    trace(w, first, "fallback", round.equal, &fallback);
    if round.equal {
        return end;
    }
    if quote_rescue(w, doc, group, first, &mut round, &fallback) {
        return end;
    }
    if depth_rescue(w, doc, group, first, &mut round, bulk, bulk_losses) {
        return end;
    }
    report_losses(w, group, &bare, &verified, &fallback, round.last, original_losses);
    end
}

fn move_case_eight_openers(check: &mut Check<'_>) {
    if check.early_closers == 0 { return; }
    let moved: HashSet<_> = check.constructs.iter().filter_map(|(node, at)| {
        let value = text(*node).as_bytes();
        (value.get(*at) == Some(&b'[') && at.checked_sub(1).and_then(|p| value.get(p)) == Some(&b'^'))
            .then_some((id(*node), *at))
    }).collect();
    for (node, at) in &moved { check.drop_escapes(*node, *at); }
    check.constructs.retain(|(node, at)| !moved.contains(&(id(*node), *at)));
}

fn repair_before_siblings<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.before_node.is_empty() { return; }
    let held: HashSet<_> = check.constructs.iter().map(|(node, _)| id(*node)).collect();
    let mut pairs = Vec::new();
    for node in group { collect_before_pairs(node, &mut pairs); }
    let positions: HashMap<_, _> = pairs.iter().enumerate().map(|(at, (node, _))| (id(*node), at)).collect();
    let mut next = HashMap::new();
    let mut successor = vec![None; pairs.len()];
    for at in (0..pairs.len()).rev() {
        let (node, kind) = pairs[at];
        let Some(&mark) = text(node).as_bytes().last() else { continue };
        let key = (mark, kind);
        successor[at] = next.get(&key).copied();
        if !held.contains(&id(node)) { next.insert(key, node); }
    }
    for (node, _) in check.before_node.clone() {
        if !held.contains(&id(node)) { continue; }
        let Some(&at) = positions.get(&id(node)) else { continue };
        let Some(next) = successor[at] else { continue };
        if let Some(last) = text(next).len().checked_sub(1) {
            super::check::escape_at(w, check, next, last);
        }
    }
}

fn collect_before_pairs<'t>(node: N<'t>, out: &mut Vec<(N<'t>, &'t str)>) {
    super::node::for_each_slot(node, false, &mut |slot, _, _| {
        let children: Vec<_> = slot.iter().collect();
        for (at, &child) in children.iter().enumerate() {
            collect_before_pairs(child, out);
            if let Some(&following) = children.get(at + 1)
                && let Some(last) = super::check::last_text(Some(child)) {
                out.push((last, ty(following)));
            }
        }
    });
}

fn narrow_losses(w: &mut Writer<'_>, group: Arr<'_>, before: usize) {
    if w.sp.losses.len() == before { return; }
    let lost: HashSet<_> = w.sp.losses[before..].iter().filter_map(|loss| loss.node).collect();
    let mut drop = HashSet::new();
    let mut within = HashMap::new();
    let mut nodes: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, seen)) = nodes.pop() {
        if !seen {
            nodes.push((node, true));
            super::node::for_each_slot(node, false, &mut |slot, _, _| {
                nodes.extend(slot.iter().map(|child| (child, false)));
            });
            continue;
        }
        let mut below = false;
        super::node::for_each_slot(node, false, &mut |slot, _, _| {
            below |= slot.iter().any(|child| within.get(&id(child)) == Some(&true));
        });
        if lost.contains(&id(node)) && below {
            drop.insert(id(node));
        }
        within.insert(id(node), below || lost.contains(&id(node)));
    }
    let mut recent = w.sp.losses.split_off(before);
    recent.retain(|loss| loss.code != "structure-unspellable" || !loss.node.is_some_and(|node| drop.contains(&node)));
    w.sp.losses.extend(recent);
    for node in drop { w.sp.lost.remove(&node); }
}

fn repair_bracket_content<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.constructs.is_empty() && check.escapes.is_empty() {
        return;
    }
    let reported: HashSet<_> = check.escapes.iter().map(|(node, at)| (id(*node), *at)).collect();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(ty(node), "link" | "span" | "inline_footnote" | "inline_extension") {
            let repairs = super::check::lone_brackets(w, check, node);
            for (text, at, _) in repairs {
                if !reported.contains(&(id(text), at)) {
                    check.closers.insert((id(text), at));
                }
            }
        }
        super::node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
}

fn repair_nested_closers<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.escapes.is_empty() {
        return;
    }
    let mut pending: Vec<_> = group.iter().map(|node| (node, Vec::<u8>::new())).collect();
    while let Some((node, marks)) = pending.pop() {
        if ty(node) == "text" {
            let value = text(node).as_bytes();
            for mark in marks {
                for (at, pair) in value.windows(2).enumerate() {
                    if pair == [mark, b'}'] && super::check::escape_at(w, check, node, at) {
                        check.closers.insert((id(node), at));
                    }
                }
            }
            continue;
        }
        let next = super::check::closing_mark(ty(node)).filter(|mark| !marks.contains(mark));
        super::node::for_each_slot(node, false, &mut |slot, _, _| {
            for child in slot.iter() {
                let mut inherited = marks.clone();
                if ty(child) != "text" {
                    if let Some(mark) = next { inherited.push(mark); }
                }
                pending.push((child, inherited));
            }
        });
    }
}

fn trace(w: &Writer<'_>, first: bool, stage: &str, equal: bool, check: &Check<'_>) {
    let Ok(filter) = std::env::var("CARVE_STAGE_TRACE") else { return };
    let source = group_source(w, first);
    if source.contains(&filter) {
        eprintln!("STAGE {stage} equal={equal} constructs={} escapes={} forms={} losses={} early={} boxed={:?} behind={:?} ousted={} retracted={} source={source:?}",
            check.constructs.len(), check.escapes.len(), check.forms.len(), check.losses.len(), check.early_closers, check.boxed, check.behind, check.ousted.len(), check.retracted.len());
        eprintln!("STAGE escapes={:?} constructs={:?}", check.escapes.iter().map(|(n, at)| (text(*n).chars().nth(*at), *at)).collect::<Vec<_>>(), check.constructs.iter().map(|(n, at)| (text(*n).chars().nth(*at), *at)).collect::<Vec<_>>());
    }
}

fn apply_candidate(w: &mut Writer<'_>, check: &Check<'_>) {
    for node in &check.forms {
        w.add_form(id(*node));
    }
    for (node, at) in &check.retracted {
        if let Some(offsets) = w.sp.escapes.get_mut(&id(*node)) {
            offsets.retain(|offset| offset != at);
        }
    }
    for (node, at) in &check.escapes {
        w.add_escape(*node, *at);
    }
}

fn may_parse(w: &mut Writer<'_>, group: Arr<'_>, first: bool) -> bool {
    let charge = usize::from(!first) + w.lines.iter().map(|line| line.len() + 1).sum::<usize>();
    if w.work_chars.saturating_add(charge) <= w.work_limit && w.work_chars.saturating_add(charge) <= w.work_cap {
        return true;
    }
    if let Some(node) = group.first() {
        refuse_repair(w, node);
    }
    false
}

fn report_losses<'t>(
    w: &mut Writer<'_>,
    group: Arr<'_>,
    bare: &Check<'t>,
    verified: &Check<'t>,
    fallback: &Check<'t>,
    last: Option<crate::view::V<'_>>,
    before: usize,
) {
    let relevant = if !fallback.losses.is_empty() {
        fallback
    } else if !verified.losses.is_empty() {
        verified
    } else {
        bare
    };
    for (node, field) in &relevant.losses {
        if field.is_none() {
            let mut below = Vec::new();
            super::node::descendants(*node, &mut below);
            if below.iter().any(|child| id(*child) != id(*node) && w.sp.lost.contains(&id(*child))) {
                continue;
            }
        }
        super::state::lose_at(w, node, field.as_deref(), relevant.value_at.get(&id(*node)).copied());
    }
    if w.sp.losses.len() == before {
        report_unread(w, group, last);
    }
}

fn quote_rescue<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
    fallback: &Check<'t>,
) -> bool {
    if !w.lines.iter().any(|line| line.contains('"')) {
        return false;
    }
    let quotes = quoted_openers(group);
    if quotes.is_empty() && fallback.constructs.is_empty() {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    for (node, at) in quotes.iter().chain(fallback.constructs.iter()) {
        w.add_escape(*node, *at);
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return true;
    }
    let _ = compare_group(w, doc, group, first, round);
    if round.equal {
        return true;
    }
    saved.restore(w, w.sp.losses.len(), group);
    false
}

/// The quote after a key and equals sign is a repair position only when its
/// apparent value contains a brace opener. Traverse slots, not JSON fields.
fn quoted_openers<'t>(group: Arr<'t>) -> Vec<(N<'t>, usize)> {
    let mut out = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            let value = text(node).as_bytes();
            for (at, &byte) in value.iter().enumerate() {
                if byte != b'{' {
                    continue;
                }
                let mut p = at + 1;
                let key = p;
                while value.get(p).is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
                    p += 1;
                }
                if key == p {
                    continue;
                }
                while matches!(value.get(p), Some(b' ' | b'\t')) {
                    p += 1;
                }
                if value.get(p) != Some(&b'=') {
                    continue;
                }
                p += 1;
                while matches!(value.get(p), Some(b' ' | b'\t')) {
                    p += 1;
                }
                if value.get(p) != Some(&b'"') {
                    continue;
                }
                let quote = p;
                p += 1;
                while value.get(p).is_some_and(|b| *b != b'"' && *b != b'{') {
                    p += 1;
                }
                if value.get(p) == Some(&b'{') {
                    out.push((node, quote));
                }
            }
            continue;
        }
        super::node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    out
}

fn depth_rescue<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
    bulk: SavedGroup<'t>,
    losses: usize,
) -> bool {
    let runs = capped_brackets(group);
    if runs.is_empty() {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    bulk.restore(w, losses, group);
    for (node, at) in runs {
        w.add_escape(node, at);
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return true;
    }
    let _ = compare_group(w, doc, group, first, round);
    if round.equal {
        return true;
    }
    saved.restore(w, losses, group);
    false
}

fn capped_brackets<'t>(group: Arr<'t>) -> Vec<(N<'t>, usize)> {
    let mut out = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if ty(node) == "text" {
            let value = text(node).as_bytes();
            let mut run = 0;
            for (at, &byte) in value.iter().enumerate() {
                run = if byte == b'[' { run + 1 } else { 0 };
                if run > 200 {
                    out.push((node, at));
                }
            }
            continue;
        }
        super::node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    out
}
