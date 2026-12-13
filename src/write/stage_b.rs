//! The bounded C2-W-088 group procedure with document-wide parse accounting.

use super::check::Check;
use super::node::{N, children, id, span, text};
use super::state::Writer;
use super::{
    GroupCertificate, GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds,
    group_end, group_source, pairs, reads_as, refuse_repair, report_unread, reset_lines,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use rescues::{RescueSeed, depth_rescue, kind_rescue_now_or_later, quote_rescue};
use std::collections::{HashMap, HashSet};

pub(super) use rescues::{DeferredKindRescue, deferred_kind_rescue};

#[path = "stage_b_backticks.rs"]
mod backticks;
#[path = "stage_b_brackets.rs"]
mod brackets;
#[path = "stage_b_capped.rs"]
mod capped;
#[path = "stage_b_forest.rs"]
mod forest;
#[path = "stage_b_prune.rs"]
mod prune;
#[path = "stage_b_rescues.rs"]
mod rescues;
#[path = "table_cert.rs"]
mod table_cert;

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
    reads: GroupReads<'_>,
) -> usize {
    w.authored_counter_settled = false;
    w.group_certificate = GroupCertificate::None;
    w.bracket_kind_reported = false;
    w.reported_openers.clear();
    w.reported_stars.clear();
    w.kept_trials.clear();
    w.table_notes.clear();
    w.kind_failed = false;
    w.kind_keys_only = false;
    w.kind_escapes = true;
    w.closer_kinds = false;
    w.report_behind = true;
    w.deferred_kind_rescue = None;
    let end = group_end(w, children(doc), from);
    let group = children(doc).slice(from, end).unwrap_or_else(Arr::empty);
    let round = Round {
        chunks: reads.kept,
        reads: reads.reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
        rescue: false,
    };
    StageB {
        w,
        doc,
        group,
        first,
        round,
    }
    .run();
    end
}

struct Choices<'t> {
    direct: Vec<(N<'t>, usize)>,
    reported: Vec<(N<'t>, usize)>,
    kind_openers: Vec<(N<'t>, usize)>,
    /// Bare-round trials no C2-W-125 row asked for, which the fallback leaves to the authored block.
    rowless: HashSet<(usize, usize)>,
}

struct StageB<'w, 't, 'r> {
    w: &'w mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: Round<'r>,
}

impl<'t> StageB<'_, 't, '_> {
    fn write(&mut self) {
        reset_lines(self.w);
        blocks::write_blocks(self.w, self.group, "", 0, false);
    }

    fn may_parse(&mut self) -> bool {
        may_parse(self.w, self.group, self.first)
    }

    fn compare(&mut self) -> Check<'t> {
        compare_group(self.w, self.doc, self.group, self.first, &mut self.round)
    }

    /// C2-W-069, C2-W-088: the bare text carries the braced forms its own parse asks for, so the kinds come from
    /// the parse of that text (carve#7900). A form stands only where that parse reads back or still reports a kind
    /// or a form. `None` when the group may not be parsed again.
    fn bare(&mut self) -> Option<Check<'t>> {
        let bare = self.compare();
        if self.round.equal || self.authored_pair_shortcut() || bare.forms.is_empty() {
            return Some(bare);
        }
        let losses = self.w.sp.losses.len();
        let unformed = SavedGroup::new(self.w, self.group);
        for node in &bare.forms {
            if !brackets::repaired_below(&bare, *node) {
                self.w.add_form(id(*node));
            }
        }
        self.write();
        if !self.may_parse() {
            return None;
        }
        let formed = self.compare();
        if self.round.equal || !formed.constructs.is_empty() || !formed.forms.is_empty() {
            return Some(formed);
        }
        unformed.restore(self.w, losses, self.group);
        self.write();
        Some(bare)
    }

    fn authored_pair_shortcut(&mut self) -> bool {
        let Some(parsed) = self.round.last else {
            return false;
        };
        let reads = GroupReads {
            kept: self.round.chunks,
            reads: self.round.reads,
        };
        let Some(lines) = super::counter::authored_capped_paragraph(
            self.w, self.doc, self.group, parsed, self.first, reads,
        ) else {
            return false;
        };
        self.w.lines = lines;
        self.w.authored_counter_settled = true;
        self.round.equal = true;
        true
    }

    /// A capped parse can split the leaf's bracket text among inline nodes before its reported
    /// bracket opener. The complete bracket-kind candidate spans those nodes (C2-W-088).
    fn capped_bracket_candidate(&mut self, bare: &Check<'t>) -> bool {
        let leaves = brackets::capped_bracket_leaves(self.group, &bare.escapes);
        if leaves.is_empty() {
            return false;
        }
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        for leaf in leaves {
            brackets::escape_all_text_brackets(self.w, leaf);
        }
        self.write();
        if self.may_parse() {
            let _ = self.compare();
            if self.round.equal {
                return true;
            }
        }
        saved.restore(self.w, losses, self.group);
        false
    }

    fn run(&mut self) {
        let start_losses = self.w.sp.losses.len();
        self.write();
        if table_cert::certifies_plain_rows(self.w, self.group) {
            self.w.group_certificate = GroupCertificate::PlainRows;
            return;
        }
        if self.w.sp.losses.len() == start_losses {
            let bracket_texts = forest::bracket_texts(self.group);
            if !bracket_texts.is_empty() {
                for text in bracket_texts {
                    self.w.add_escape(text, 0);
                }
                self.write();
                return;
            }
        }
        if self.w.lines.is_empty() || !self.may_parse() {
            return;
        }
        let Some(mut bare) = self.bare() else {
            return;
        };
        if self.round.equal {
            return;
        }
        if self.early_candidate(&bare) {
            return;
        }
        if self.first && initial_blank(self.w, self.group, &bare, self.round.last, start_losses) {
            self.w.blank_first = true;
        }
        self.first &= !self.w.blank_first;
        let original = SavedGroup::new(self.w, self.group);
        let original_losses = self.w.sp.losses.len();
        let case_eight = super::check::seed_text_note_closers(self.w, self.group) > 0;
        move_case_eight_openers(&mut bare, case_eight);
        let choices = self.prepare(&mut bare);
        self.write();
        if !self.may_parse() {
            return;
        }
        let mut verified = self.compare();
        if self.round.equal {
            return;
        }
        // A kind in the candidate can repair its dependent closer.
        if !verified.constructs.is_empty() {
            brackets::drop_behind_except_backticks(&mut verified);
        }
        self.fallback(&bare, &verified, &choices, original, original_losses);
    }

    fn early_candidate(&mut self, bare: &Check<'t>) -> bool {
        self.capped_bracket_candidate(bare) || self.try_leading_blank()
    }

    /// C2-W-099: try a leading blank before escaping openers hidden by line 1.
    fn try_leading_blank(&mut self) -> bool {
        if !self.first
            || self
                .group
                .first()
                .is_none_or(|node| kind(node) != NodeKind::Paragraph)
            || self.round.last.is_none_or(|doc| {
                children(doc)
                    .first()
                    .is_none_or(|node| kind(node) == NodeKind::Paragraph)
            })
            || !may_parse(self.w, self.group, false)
        {
            return false;
        }
        let source = format!("\n{}", group_source(self.w, true));
        let reads = GroupReads {
            kept: self.round.chunks,
            reads: self.round.reads,
        };
        if !reads.read(self.w, source, |w, parsed| reads_as(w, self.group, parsed)) {
            return false;
        }
        self.w.blank_first = true;
        self.round.equal = true;
        true
    }

    fn prepare(&mut self, bare: &mut Check<'t>) -> Choices<'t> {
        if !bare.constructs.is_empty() {
            brackets::drop_behind_except_backticks(bare);
            let holders: HashSet<_> = bare.constructs.iter().map(|(node, _)| id(*node)).collect();
            for (node, at) in bare.before_node.clone() {
                if holders.contains(&id(node)) {
                    bare.drop_escapes(id(node), at);
                }
            }
        }
        super::check::drop_early_trials(bare);
        repair_bracket_content(self.w, bare, self.group);
        super::check::drop_dependent_trials(bare);
        brackets::drop_literal_carets(self.w, bare);
        bare.constructs
            .retain(|(node, at)| !bare.read_on.contains(&(id(*node), *at)));
        brackets::repair_nested_closers(self.w, bare, self.group);
        repair_before_siblings(self.w, bare, self.group);
        escape_comment_text(self.w, bare, self.group);
        mark_reported_line_kinds(self.w, bare, self.group);
        let reported: HashSet<_> = bare
            .constructs
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        let mut choices = Choices {
            direct: bare
                .escapes
                .iter()
                .filter(|(node, at)| !reported.contains(&(id(*node), *at)))
                .copied()
                .collect(),
            reported: bare.constructs.clone(),
            kind_openers: Vec::new(),
            rowless: if self.w.authored.is_some() {
                bare.rowless_trials.clone()
            } else {
                HashSet::new()
            },
        };
        let kinds: HashSet<_> = choices
            .reported
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        for (node, at) in &choices.direct {
            let task_kind = bare.boxed.is_some() && text(*node).as_bytes().get(*at) == Some(&b'[');
            if !kinds.contains(&(id(*node), *at))
                && !task_kind
                && !bare.line_escapes.contains(&(id(*node), *at))
            {
                bare.closers.insert((id(*node), *at));
            }
        }
        let before_kinds: HashSet<_> = bare
            .escapes
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        escape_kinds(self.w, bare, self.group);
        choices.kind_openers = bare
            .escapes
            .iter()
            .copied()
            .filter(|(node, at)| !before_kinds.contains(&(id(*node), *at)))
            .collect();
        brackets::drop_literal_carets(self.w, bare);
        let active: HashSet<_> = bare
            .escapes
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        choices.direct.retain(|(node, at)| {
            !matches!(text(*node).as_bytes().get(*at).copied(), Some(b'#' | b'%'))
                || active.contains(&(id(*node), *at))
        });
        repair_bracket_content(self.w, bare, self.group);
        brackets::repair_nested_closers(self.w, bare, self.group);
        apply_candidate(self.w, bare);
        drop_case_eight_carets(self.w, self.group);
        choices
    }

    fn fallback(
        &mut self,
        bare: &Check<'t>,
        verified: &Check<'t>,
        choices: &Choices<'t>,
        original: SavedGroup<'t>,
        losses: usize,
    ) {
        let bulk = SavedGroup::new(self.w, self.group);
        let bulk_losses = self.w.sp.losses.len();
        original.restore(self.w, losses, self.group);
        self.apply_fallback(verified, choices);
        self.write();
        if !self.may_parse() {
            return;
        }
        let fallback = self.compare();
        if self.round.equal {
            return;
        }
        if quote_rescue(
            self.w,
            self.doc,
            self.group,
            self.first,
            &mut self.round,
            &fallback,
        ) {
            return;
        }
        if depth_rescue(
            self.w,
            self.doc,
            self.group,
            self.first,
            &mut self.round,
            &bulk,
            bulk_losses,
        ) {
            return;
        }
        let collapsed = collapsed_reference_texts(self.group);
        let repairs = self.verified_repairs(verified, &collapsed);
        let seed = RescueSeed::new([bare, verified, &fallback], &choices.reported, repairs);
        let at = (self.doc, self.group, self.first);
        if kind_rescue_now_or_later(self.w, at, &mut self.round, bulk, seed) {
            return;
        }
        if self.pair_rescue(&fallback) {
            return;
        }
        report_losses(
            self.w,
            self.group,
            bare,
            verified,
            &fallback,
            self.round.last,
            losses,
        );
        self.prune_dollar_escapes();
    }

    /// Combine a pair opener with the repairs the failed fallback parse
    /// requested, then keep the candidate only when it reads back.
    fn pair_rescue(&mut self, fallback: &Check<'t>) -> bool {
        // A root paragraph can keep authored quote markers as literal text.
        // Only container blocks need the pair repair after marker rewriting.
        if self.group.len() == 1
            && self
                .group
                .first()
                .is_some_and(|node| kind(node) == NodeKind::Paragraph)
        {
            return false;
        }
        let asked = pairs::asked(self.w, self.group);
        if asked.is_empty() {
            return false;
        }
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        for (node, at) in asked.iter().chain(&fallback.escapes) {
            self.w.add_escape(*node, *at);
        }
        let mut scanned = HashSet::new();
        for (node, _) in &asked {
            if !scanned.insert(id(*node)) {
                continue;
            }
            let source = text(*node);
            for at in authored_backticks(self.w, *node) {
                self.w.add_escape(*node, at);
            }
            for (at, _) in source.match_indices('`') {
                if source
                    .as_bytes()
                    .get(at.wrapping_sub(1))
                    .is_some_and(|&byte| pairs::is_mark_byte(byte))
                {
                    self.w.add_escape(*node, at);
                }
            }
        }
        self.write();
        if self.may_parse() {
            let _ = self.compare();
            if self.round.equal {
                return true;
            }
        }
        saved.restore(self.w, losses, self.group);
        false
    }

    fn apply_fallback(&mut self, verified: &Check<'t>, choices: &Choices<'t>) {
        let mut offsets = HashSet::new();
        let collapsed = collapsed_reference_texts(self.group);
        for (node, at) in choices
            .reported
            .iter()
            .chain(choices.kind_openers.iter())
            .chain(verified.constructs.iter())
            .chain(
                choices
                    .direct
                    .iter()
                    .filter(|(node, at)| !choices.rowless.contains(&(id(*node), *at))),
            )
        {
            if collapsed.contains(&id(*node)) && text(*node).as_bytes().get(*at) == Some(&b'[') {
                continue;
            }
            if offsets.insert((id(*node), *at)) {
                self.w.add_escape(*node, *at);
            }
        }
        for (node, at) in self.verified_repairs(verified, &collapsed) {
            if offsets.insert((id(node), at)) {
                self.w.add_escape(node, at);
            }
        }
        drop_case_eight_carets(self.w, self.group);
    }

    /// The repairs of the verified comparison the fallback adds beside the reported openers and direct repairs.
    fn verified_repairs(
        &self,
        verified: &Check<'t>,
        collapsed: &HashSet<usize>,
    ) -> Vec<(N<'t>, usize)> {
        let constructs: HashSet<_> = verified
            .constructs
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        // A trial no C2-W-125 row asked for gives way to the authored block, as in carve-js (carve-rs#5596).
        let rowless = |key: &(usize, usize)| {
            self.w.authored.is_some() && verified.rowless_trials.contains(key)
        };
        verified
            .escapes
            .iter()
            .copied()
            .filter(|&(node, at)| {
                let key = (id(node), at);
                let skipped =
                    collapsed.contains(&key.0) || constructs.contains(&key) || rowless(&key);
                !skipped
            })
            .collect()
    }
}

fn mark_reported_line_kinds(w: &Writer<'_>, check: &mut Check<'_>, group: Arr<'_>) {
    let paragraph_lost = check.losses.iter().any(|(node, field)| {
        matches!(kind(*node), NodeKind::Paragraph | NodeKind::CellParagraph)
            && (field.is_none() || field.as_deref() == Some("attrs"))
    });
    if !paragraph_lost || check.escapes.is_empty() {
        return;
    }
    let blocks = super::kinds::KindBlocks::new(w, group);
    for (node, at) in &check.escapes {
        if text(*node).as_bytes().get(*at) == Some(&b'{') && blocks.line_key(*node, *at).is_some() {
            let key = (id(*node), *at);
            check.line_escapes.insert(key);
            check.own_escapes.remove(&key);
        }
    }
}

fn initial_blank(
    w: &Writer<'_>,
    group: Arr<'_>,
    bare: &Check<'_>,
    parsed: Option<crate::view::V<'_>>,
    losses: usize,
) -> bool {
    if group
        .first()
        .is_none_or(|node| kind(node) != NodeKind::Paragraph)
    {
        return false;
    }
    if w.lines
        .first()
        .is_some_and(|line| line.starts_with('\u{feff}'))
    {
        return true;
    }
    let first_read = parsed.and_then(|doc| children(doc).first());
    first_read.is_some_and(|node| kind(node) != NodeKind::Paragraph)
        && w.sp.losses.len() == losses
        && !bare.losses.is_empty()
        && bare.losses.iter().all(|(_, field)| field.is_none())
        && bare.escapes.is_empty()
        && bare.forms.is_empty()
        && bare.constructs.is_empty()
}

fn move_case_eight_openers(check: &mut Check<'_>, case_eight: bool) {
    if check.early_closers == 0 && !case_eight {
        return;
    }
    let moved: HashSet<_> = check
        .constructs
        .iter()
        .filter_map(|(node, at)| {
            let value = text(*node).as_bytes();
            (value.get(*at) == Some(&b'[')
                && at.checked_sub(1).and_then(|p| value.get(p)) == Some(&b'^'))
            .then_some((id(*node), *at))
        })
        .collect();
    for (node, at) in &moved {
        check.drop_escapes(*node, *at);
    }
    check
        .constructs
        .retain(|(node, at)| !moved.contains(&(id(*node), *at)));
}

fn drop_case_eight_carets(w: &mut Writer<'_>, group: Arr<'_>) {
    if w.case_eight_links.is_empty() {
        return;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if w.case_eight_links.contains(&id(node))
            && kind(node) == NodeKind::Link
            && let Some(first) = children(node)
                .first()
                .filter(|n| kind(*n) == NodeKind::Text)
            && let Some(offsets) = w.sp.escapes.get_mut(&id(first))
        {
            offsets.retain(|at| *at != 0);
        }
        super::node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
}

fn escape_comment_text<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            let value = text(node).as_bytes();
            for (at, pair) in value.windows(2).enumerate() {
                if pair == b"%%"
                    && at
                        .checked_sub(1)
                        .and_then(|i| value.get(i))
                        .is_some_and(u8::is_ascii_whitespace)
                {
                    super::check::escape_at(w, check, node, at);
                }
            }
        } else {
            super::node::for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
}

fn collapsed_reference_texts(group: Arr<'_>) -> HashSet<usize> {
    let mut texts = HashSet::new();
    let mut pending: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, inside)) = pending.pop() {
        if kind(node) == NodeKind::Text {
            if inside {
                texts.insert(id(node));
            }
            continue;
        }
        let label = inside
            || matches!(kind(node), NodeKind::Link | NodeKind::Image)
                && matches!(
                    super::node::s(node, "refForm"),
                    Some("collapsed" | "shortcut")
                );
        super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().map(|child| (child, label)));
        });
    }
    texts
}

fn repair_before_siblings<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.before_node.is_empty() {
        return;
    }
    let held: HashSet<_> = check.constructs.iter().map(|(node, _)| id(*node)).collect();
    let mut pairs = Vec::new();
    for node in group {
        collect_before_pairs(node, &mut pairs);
    }
    let positions: HashMap<_, _> = pairs
        .iter()
        .enumerate()
        .map(|(at, (node, _))| (id(*node), at))
        .collect();
    let mut next = HashMap::new();
    let mut successor = vec![None; pairs.len()];
    for at in (0..pairs.len()).rev() {
        let Some(&(node, kind)) = pairs.get(at) else {
            continue;
        };
        let Some(&mark) = text(node).as_bytes().last() else {
            continue;
        };
        let key = (mark, kind);
        if let Some(slot) = successor.get_mut(at) {
            *slot = next.get(&key).copied();
        }
        if !held.contains(&id(node)) {
            next.insert(key, node);
        }
    }
    for (node, _) in check.before_node.clone() {
        if !held.contains(&id(node)) {
            continue;
        }
        let Some(&at) = positions.get(&id(node)) else {
            continue;
        };
        let Some(next) = successor.get(at).copied().flatten() else {
            continue;
        };
        if let Some(last) = text(next).len().checked_sub(1) {
            super::check::escape_at(w, check, next, last);
        }
    }
}

fn collect_before_pairs<'t>(node: N<'t>, out: &mut Vec<(N<'t>, NodeKind)>) {
    super::node::for_each_slot(node, false, &mut |slot, _, _| {
        let children: Vec<_> = slot.iter().collect();
        for (at, &child) in children.iter().enumerate() {
            collect_before_pairs(child, out);
            if let Some(&following) = children.get(at + 1)
                && let Some(last) = super::check::last_text(Some(child))
            {
                out.push((last, kind(following)));
            }
        }
    });
}

/// Preserve the escaped backticks of a text node whose authored span is still available.
fn authored_backticks(w: &Writer<'_>, node: N<'_>) -> Vec<usize> {
    let Some((from, to)) = span(node) else {
        return Vec::new();
    };
    let Some(raw) = w
        .authored
        .as_deref()
        .and_then(|source| source.get(from..to))
    else {
        return Vec::new();
    };
    let positions: Vec<_> = text(node).match_indices('`').map(|(at, _)| at).collect();
    let escaped: Vec<_> = raw
        .match_indices('`')
        .map(|(at, _)| {
            raw.as_bytes()
                .get(..at)
                .unwrap_or_default()
                .iter()
                .rev()
                .take_while(|&&ch| ch == b'\\')
                .count()
                % 2
                == 1
        })
        .collect();
    if positions.len() != escaped.len() {
        return Vec::new();
    }
    positions
        .into_iter()
        .zip(escaped)
        .filter_map(|(at, escaped)| escaped.then_some(at))
        .collect()
}

fn narrow_losses(w: &mut Writer<'_>, group: Arr<'_>, before: usize) {
    if w.sp.losses.len() == before {
        return;
    }
    let lost: HashSet<_> =
        w.sp.losses
            .get(before..)
            .unwrap_or(&[])
            .iter()
            .filter_map(|loss| loss.node)
            .collect();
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
            below |= slot
                .iter()
                .any(|child| within.get(&id(child)) == Some(&true));
        });
        let independent_ruby =
            matches!(node, V::Node(crate::ast::Node::Ruby(_))) || node.get("pairs").is_some();
        if lost.contains(&id(node)) && below && !independent_ruby {
            drop.insert(id(node));
        }
        within.insert(id(node), below || lost.contains(&id(node)));
    }
    let mut recent = w.sp.losses.split_off(before);
    let key_losses: HashSet<_> = recent
        .iter()
        .filter(|loss| {
            loss.code == "field-unspellable"
                && loss
                    .step
                    .as_deref()
                    .is_some_and(|step| step.starts_with("/attrs/keyValues/"))
        })
        .filter_map(|loss| loss.node)
        .collect();
    recent.retain(|loss| {
        loss.code != "structure-unspellable"
            || !loss
                .node
                .is_some_and(|node| drop.contains(&node) || key_losses.contains(&node))
    });
    w.sp.losses.extend(recent);
    for node in drop {
        w.sp.lost.remove(&node);
    }
}

fn repair_bracket_content<'t>(w: &Writer<'t>, check: &mut Check<'t>, group: Arr<'t>) {
    if check.constructs.is_empty() && check.escapes.is_empty() {
        return;
    }
    let reported: HashSet<_> = check
        .escapes
        .iter()
        .map(|(node, at)| (id(*node), *at))
        .collect();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(
            kind(node),
            NodeKind::Link | NodeKind::Span | NodeKind::InlineFootnote | NodeKind::InlineExtension
        ) {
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

fn apply_candidate(w: &mut Writer<'_>, check: &Check<'_>) {
    for node in &check.forms {
        if !brackets::repaired_below(check, *node) {
            w.add_form(id(*node));
        }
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

pub(super) fn may_parse(w: &mut Writer<'_>, group: Arr<'_>, first: bool) -> bool {
    let charge = usize::from(!first) + w.lines.iter().map(|line| line.len() + 1).sum::<usize>();
    if w.work_chars.saturating_add(charge) <= w.work_limit
        && w.work_chars.saturating_add(charge) <= w.work_cap
    {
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
    _fallback: &Check<'t>,
    last: Option<crate::view::V<'_>>,
    before: usize,
) {
    let relevant = if verified.losses.is_empty() {
        bare
    } else {
        verified
    };
    for (node, field) in &relevant.losses {
        if field.is_none() {
            let mut below = Vec::new();
            super::node::descendants(*node, &mut below);
            if below
                .iter()
                .any(|child| id(*child) != id(*node) && w.sp.lost.contains(&id(*child)))
            {
                continue;
            }
        }
        super::state::lose_at(
            w,
            node,
            field.as_deref(),
            relevant.value_at.get(&id(*node)).copied(),
        );
    }
    backticks::report_backtick_losses(w, group, last);
    if w.sp.losses.len() == before {
        report_unread(w, group, last);
    }
}
