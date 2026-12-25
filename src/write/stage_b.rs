//! The bounded C2-W-088 group procedure with document-wide parse accounting.

use super::check::Check;
use super::node::{N, children, id, text};
use super::state::{WaitingRescues, Writer};
use super::{
    GroupCertificate, GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds,
    group_end, group_source, pairs, reads_as, refuse_repair, reset_lines,
};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use rescues::{RescueSeed, depth_rescue, kind_rescue_now_or_later, quote_rescue};
use std::collections::{HashMap, HashSet};

pub(super) use late::{LateRescue, late_rescue};
pub(super) use note_carets::keep_lost_pairs;
pub(super) use rescues::{DeferredKindRescue, deferred_kind_rescue};
pub(super) use signs::{joined_head, spell_joined_signs};

#[path = "stage_b_alts.rs"]
mod alts;
#[path = "stage_b_backticks.rs"]
mod backticks;
#[path = "stage_b_brackets.rs"]
mod brackets;
#[path = "stage_b_cap_openers.rs"]
mod cap_openers;
#[path = "stage_b_capped.rs"]
mod capped;
#[path = "stage_b_choices.rs"]
mod choices;
#[path = "stage_b_crowded.rs"]
mod crowded;
#[path = "stage_b_first_line.rs"]
mod first_line;
#[path = "stage_b_forest.rs"]
mod forest;
#[path = "stage_b_late.rs"]
mod late;
#[path = "stage_b_losses.rs"]
mod losses;
#[path = "stage_b_restart.rs"]
mod restart;
use restart::Restart;
#[path = "stage_b_note_carets.rs"]
mod note_carets;
#[path = "stage_b_notes.rs"]
mod notes;
#[path = "stage_b_prune.rs"]
mod prune;
#[path = "stage_b_rescues.rs"]
mod rescues;
#[path = "stage_b_scan.rs"]
mod scan;
#[path = "stage_b_siblings.rs"]
mod siblings;
#[path = "stage_b_signs.rs"]
mod signs;
#[path = "stage_b_stride.rs"]
mod stride;
#[path = "table_cert.rs"]
mod table_cert;
#[path = "stage_b_walk.rs"]
mod walk;
use losses::report_losses;
use siblings::{authored_backticks, repair_before_siblings};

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
    w.settlement.authored_counter = false;
    w.group_certificate = GroupCertificate::None;
    w.bracket_kind_reported = false;
    w.reported.openers.clear();
    w.reported.stars.clear();
    w.kept_trials.clear();
    w.beside_note.table_notes.clear();
    w.kind_failed = false;
    w.kind_keys_only = false;
    w.kind_escapes = true;
    w.closer_kinds = false;
    w.report_behind = true;
    w.waiting = WaitingRescues::default();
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
        reported: w.sp.losses.len(),
        w,
        doc,
        group,
        first,
        round,
        restart: None,
        restarted: false,
        context_blank: false,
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
    reported: usize,
    w: &'w mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: Round<'r>,
    restart: Option<Restart<'t>>,
    restarted: bool,
    /// C2-W-099: the bare first line asked for the blank line above it.
    context_blank: bool,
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
        let mut bare = self.compare();
        self.w.settlement.repaired |= !self.round.equal;
        if self.round.equal || self.authored_pair_shortcut() || bare.forms.is_empty() {
            return Some(bare);
        }
        let losses = self.w.sp.losses.len();
        let unformed = SavedGroup::new(self.w, self.group);
        for node in brackets::unrepaired_forms(&bare) {
            self.w.add_form(id(node));
        }
        self.write();
        if !self.may_parse() {
            return None;
        }
        let mut formed = self.compare();
        if self.round.equal || !formed.constructs.is_empty() || !formed.forms.is_empty() {
            // The form is now part of the bare spelling. A literal brace in
            // that pair which reads into its delimiter is a direct repair.
            brackets::confirm_form_repairs(&mut formed, &bare.forms);
            return Some(formed);
        }
        // A form rejected by the bare comparison is not a request for the
        // bulk candidate to try the same form again.
        if self.w.authored.is_some()
            && bare.constructs.is_empty()
            && bare.forms.iter().any(|pair| {
                children(*pair)
                    .iter()
                    .any(|n| kind(n) == NodeKind::Text && text(n).contains(ch::LBRACE))
            })
        {
            bare.forms.clear();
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
        self.w.settlement.authored_counter = true;
        self.round.equal = true;
        true
    }

    fn run(&mut self) {
        self.settle();
        self.bare_note_carets();
        self.clause_alts();
        self.drop_context_blank();
    }

    fn settle(&mut self) {
        self.w.notes.other_alts.clear();
        let start_losses = self.w.sp.losses.len();
        if self.write_first() {
            return;
        }
        if table_cert::certifies_plain_rows(self.w, self.group) {
            self.w.group_certificate = GroupCertificate::PlainRows;
            return;
        }
        if self.w.sp.losses.len() == start_losses {
            let bracket_texts = forest::bracket_texts(self.group);
            if !bracket_texts.is_empty() {
                self.w.settlement.repaired = true;
                for text in bracket_texts {
                    self.w.add_escape(text, 0);
                }
                self.write();
                return;
            }
        }
        self.rounds(start_losses);
    }

    /// The ordered procedure of C2-W-088 on the written group.
    fn rounds(&mut self, start_losses: usize) {
        if self.w.lines.is_empty() || !self.may_parse() {
            return;
        }
        self.set_first_line_context();
        let Some(mut bare) = self.bare() else {
            return;
        };
        if self.round.equal {
            return;
        }
        self.keep_restart(&bare);
        if self.try_leading_blank() {
            return;
        }
        if self.first && initial_blank(self.w, self.group, &bare, self.round.last, start_losses) {
            self.w.blank_first = true;
        }
        self.first &= !self.w.blank_first;
        // C2-W-125 case eight: the seeded closers stay in the fallback too.
        let case_eight = super::check::seed_text_note_closers(self.w, self.group) > 0;
        let original = SavedGroup::new(self.w, self.group);
        let original_losses = self.w.sp.losses.len();
        move_case_eight_openers(self.w, &mut bare, case_eight);
        let case_eight_row = case_eight && !self.w.candidates_repair_note();
        if case_eight_row {
            notes::keep_label_carets(self.group, &mut bare);
        }
        let choices = self.prepare(&mut bare, case_eight_row);
        self.bulk_and_fallback(&bare, &choices, original, original_losses);
    }

    fn bulk_and_fallback(
        &mut self,
        bare: &Check<'t>,
        choices: &Choices<'t>,
        original: SavedGroup<'t>,
        losses: usize,
    ) {
        self.write();
        if !self.may_parse() {
            return;
        }
        let mut verified = self.compare();
        if self.round.equal {
            // A lost wrapper still gets the reported-openers spelling (CC-8382).
            // Preserve the bulk repair if that spelling loses more content.
            if original.has_lost_nodes(self.w) {
                self.try_reported(&verified, choices, original, losses);
            }
            return;
        }
        // A proposed bulk opener escape can expose a closer of its enclosing pair. That closer belongs to the
        // bulk candidate under C2-W-088, before an authored-source fallback can keep the earlier spelling.
        let freed: Vec<_> = verified
            .escapes
            .iter()
            .copied()
            .filter(|(node, at)| verified.closers.contains(&(id(*node), *at)))
            .collect();
        if !freed.is_empty() && self.exposes_closers(&freed) {
            for &(node, at) in &freed {
                self.w.add_escape(node, at);
            }
            self.write();
            if !self.may_parse() {
                return;
            }
            verified = self.compare();
            if self.round.equal {
                self.prune_verified_carets(&freed);
                return;
            }
        }
        // A kind in the candidate can repair its dependent closer.
        if !verified.constructs.is_empty() {
            brackets::drop_behind_except_backticks(&mut verified);
            super::check::drop_early_trials(&mut verified);
            super::check::drop_dependent_trials(&mut verified);
        }
        self.fallback(bare, &verified, choices, &original, losses);
    }

    /// C2-W-088: a closer exposed by escaping a potential opener earlier in
    /// its text belongs to the bulk candidate. A sibling's independent
    /// repair belongs to the reported-openers-only fallback.
    fn exposes_closers(&self, freed: &[(N<'_>, usize)]) -> bool {
        let mut first = HashMap::new();
        for &(node, at) in &self.w.reported.openers {
            let start = first.entry(node).or_insert(at);
            *start = (*start).min(at);
        }
        freed
            .iter()
            .all(|(node, at)| first.get(&id(*node)).is_some_and(|start| start < at))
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

    fn try_reported(
        &mut self,
        verified: &Check<'t>,
        choices: &Choices<'t>,
        original: SavedGroup<'t>,
        losses: usize,
    ) {
        let bulk = SavedGroup::new(self.w, self.group);
        let saved = self.w.sp.losses.get(losses..).unwrap_or_default().to_vec();
        let parsed = (self.round.last, self.round.source);
        original.restore(self.w, losses, self.group);
        self.apply_fallback(verified, choices);
        self.write();
        if self.may_parse() {
            self.compare();
            if self.round.equal {
                return;
            }
        }
        bulk.restore(self.w, losses, self.group);
        self.w.sp.losses.extend(saved);
        (self.round.last, self.round.source) = parsed;
        self.round.equal = true;
    }

    fn fallback(
        &mut self,
        bare: &Check<'t>,
        verified: &Check<'t>,
        choices: &Choices<'t>,
        original: &SavedGroup<'t>,
        losses: usize,
    ) {
        let bulk = SavedGroup::new(self.w, self.group);
        let bulk_losses = self.w.sp.losses.len();
        original.clone().restore(self.w, losses, self.group);
        self.apply_fallback(verified, choices);
        self.write();
        if !self.may_parse() {
            return;
        }
        let fallback = self.compare();
        if self.round.equal {
            self.prune_verified_carets(&verified.escapes);
            return;
        }
        if self.quote_or_depth_rescue(&fallback, &bulk, bulk_losses) {
            return;
        }
        let collapsed = collapsed_reference_texts(self.group);
        let repairs = self.verified_repairs(verified, &collapsed);
        let mut seed = RescueSeed::new([bare, verified, &fallback], &choices.reported, repairs);
        let at = (self.doc, self.group, self.first);
        seed.collect_dash_repairs(self.group);
        seed.heads = signs::head_repairs(self.w, self.group);
        if kind_rescue_now_or_later(self.w, at, &mut self.round, bulk, seed) {
            self.prune_verified_carets(&fallback.escapes);
            return;
        }
        if self.rescue_now_or_later(original, &fallback.escapes) {
            return;
        }
        report_losses(
            self.w,
            self.group,
            bare,
            verified,
            &fallback,
            self.round.last,
            self.reported,
        );
        self.prune_dollar_escapes();
    }

    fn quote_or_depth_rescue(
        &mut self,
        fallback: &Check<'t>,
        bulk: &SavedGroup<'t>,
        losses: usize,
    ) -> bool {
        let (doc, group, first) = (self.doc, self.group, self.first);
        quote_rescue(self.w, doc, group, first, &mut self.round, fallback)
            || depth_rescue(self.w, doc, group, first, &mut self.round, bulk, losses)
    }

    /// Combine a pair opener with the repairs the failed fallback parse
    /// requested, then keep the candidate only when it reads back.
    fn pair_rescue(&mut self, requested: &[(N<'t>, usize)]) -> bool {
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
        // A provisional kind repair must not preempt authored leaf
        // recovery when the source already spells the literal ticks.
        // Multiline containers still need marker repairs after the
        // continuation prefixes change.
        if self.w.lines.len() == 1
            && asked
                .iter()
                .any(|(node, _)| !authored_backticks(self.w, *node).is_empty())
        {
            return false;
        }
        if asked.is_empty() {
            return false;
        }
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        for (node, at) in asked.iter().chain(requested) {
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
            for (at, _) in source.match_indices(ch::TICK) {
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
        if !self.may_parse() {
            saved.restore(self.w, losses, self.group);
            // C2-W-133: the refusal is reported, also where the earlier spelling stays.
            if let Some(node) = self.group.first() {
                refuse_repair(self.w, node);
            }
            return false;
        }
        let _ = self.compare();
        if !self.round.equal {
            saved.restore(self.w, losses, self.group);
        }
        self.round.equal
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
        if text(*node).as_bytes().get(*at) == Some(&byte::LBRACE)
            && blocks.line_key(*node, *at).is_some()
        {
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
    let first_read = parsed.and_then(|doc| children(doc).first());
    first_read.is_some_and(|node| kind(node) != NodeKind::Paragraph)
        && w.sp.losses.len() == losses
        && !bare.losses.is_empty()
        && bare.losses.iter().all(|(_, field)| field.is_none())
        && bare.escapes.is_empty()
        && bare.forms.is_empty()
        && bare.constructs.is_empty()
}

fn move_case_eight_openers(w: &Writer<'_>, check: &mut Check<'_>, case_eight: bool) {
    if check.early_closers == 0 && !case_eight {
        return;
    }
    let moved: HashSet<_> = check
        .constructs
        .iter()
        .filter_map(|(node, at)| {
            let value = text(*node).as_bytes();
            // The depth scan has already selected the outer note's early
            // closers. Nested bracket pairs balance at their own depth.
            if case_eight
                && value.get(*at) == Some(&byte::RBRACKET)
                && w.has_escapes(*node)
                && !w.escapes_of(*node).contains(at)
            {
                return Some((id(*node), *at));
            }
            (value.get(*at) == Some(&byte::LBRACKET)
                && at.checked_sub(1).and_then(|p| value.get(p)) == Some(&byte::CARET))
            .then_some((id(*node), *at))
        })
        .collect();
    check.take_escapes_if(|node, at| moved.contains(&(id(node), at)));
    check
        .constructs
        .retain(|(node, at)| !moved.contains(&(id(*node), *at)));
}

fn drop_case_eight_carets(w: &mut Writer<'_>, group: Arr<'_>) {
    if w.notes.case_eight.is_empty() {
        return;
    }
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if w.notes.case_eight.contains(&id(node))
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
            for (at, pair) in value.windows(grammar::LINE_COMMENT.len()).enumerate() {
                if pair == grammar::LINE_COMMENT.as_bytes()
                    && at
                        .checked_sub(1)
                        .and_then(|i| value.get(i))
                        .is_some_and(|b| matches!(b, b' ' | b'\t'))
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
    texts_inside(group, |node| {
        matches!(kind(node), NodeKind::Link | NodeKind::Image) && grammar::content_label(node)
    })
}

/// The texts of the group with an ancestor for which `holds` is true.
fn texts_inside<'t>(group: Arr<'t>, holds: impl Fn(N<'t>) -> bool) -> HashSet<usize> {
    let mut texts = HashSet::new();
    let mut pending: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, inside)) = pending.pop() {
        if kind(node) == NodeKind::Text {
            if inside {
                texts.insert(id(node));
            }
            continue;
        }
        let inside = inside || holds(node);
        super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().map(|child| (child, inside)));
        });
    }
    texts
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
        // C2-A-175 wrappers and a snippet without a value (C2-B-236) lose their own structure independently of their
        // children.
        if lost.contains(&id(node))
            && below
            && !super::check::has_no_spelling(w, node)
            && !super::snippet_lines::is_unwritten(node)
            && !w.read_forms.unread.contains(&id(node))
        {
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
        w.sp.lost.remove_place(node, None);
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
        if grammar::bracket_barrier(kind(node)) {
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
    for node in brackets::unrepaired_forms(check) {
        w.add_form(id(node));
    }
    for (node, at) in &check.retracted {
        if let Some(offsets) = w.sp.escapes.get_mut(&id(*node)) {
            offsets.retain(|offset| offset != at);
        }
    }
    for (node, at) in &check.escapes {
        // C2-W-088: a speculative brace or caret outside the repair rows belongs
        // to kind rescue, after the authored block has had its turn.
        if w.authored.is_some()
            && check.rowless_trials.contains(&(id(*node), *at))
            && matches!(
                text(*node).as_bytes().get(*at),
                Some(&(byte::LBRACE | byte::CARET))
            )
        {
            continue;
        }
        w.add_escape(*node, *at);
    }
}

pub(super) fn may_parse(w: &mut Writer<'_>, group: Arr<'_>, first: bool) -> bool {
    if fits_budget(w, first) {
        return true;
    }
    if let Some(node) = group.first() {
        refuse_repair(w, node);
    }
    false
}

/// C2-W-133: whether the work budget still covers a parse of the written group.
fn fits_budget(w: &Writer<'_>, first: bool) -> bool {
    let charge = usize::from(!first) + w.lines.iter().map(|line| line.len() + 1).sum::<usize>();
    budget_covers(w, charge)
}

/// C2-W-133: whether the work budget still covers parses of `chars` characters.
pub(super) fn budget_covers(w: &Writer<'_>, chars: usize) -> bool {
    w.work_chars.saturating_add(chars) <= w.work_limit.min(w.work_cap)
}
