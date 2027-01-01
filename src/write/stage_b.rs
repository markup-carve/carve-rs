//! The bounded C2-W-088 group procedure with document-wide parse accounting.

use super::check::Check;
use super::node::{N, children, id, text};
use super::state::{WaitingSteps, Writer};
use super::{
    GroupCertificate, GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds,
    group_end, group_source, reads_as, refuse_repair, reset_lines,
};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::inline;
use crate::write::node::kind;
use bulk::FailedBulk;
use plain::Outcome;
use std::collections::{HashMap, HashSet};

pub(super) use attribute_quote::restore_attribute_quotes;
pub(super) use late::{LateNote, late_note};
pub(super) use nearest::take_nearest;
pub(super) use note_carets::{
    bare_carets_beside_authored, keep_lost_pairs, keep_pending_lone, respell_authored_carets,
};
pub(super) use plain::PlainFallback;
pub(super) use sign_key::SignKey;
pub(super) use signs::{joined_head, spell_joined_signs};

#[path = "stage_b_alts.rs"]
mod alts;
#[path = "stage_b_attribute_quote.rs"]
mod attribute_quote;
#[path = "stage_b_backticks.rs"]
mod backticks;
#[path = "stage_b_brackets.rs"]
mod brackets;
#[path = "stage_b_bulk.rs"]
mod bulk;
#[path = "stage_b_cell_backticks.rs"]
mod cell_backticks;
#[path = "stage_b_choices.rs"]
mod choices;
#[path = "stage_b_comments.rs"]
mod comments;
#[path = "stage_b_first_line.rs"]
mod first_line;
#[path = "stage_b_forest.rs"]
mod forest;
#[path = "stage_b_late.rs"]
mod late;
#[path = "stage_b_lone_blocks.rs"]
mod lone_blocks;
#[path = "stage_b_losses.rs"]
mod losses;
#[path = "stage_b_restart.rs"]
mod restart;
use restart::Restart;
#[path = "stage_b_nearest.rs"]
mod nearest;
#[path = "stage_b_note_carets.rs"]
mod note_carets;
#[path = "stage_b_note_form.rs"]
mod note_form;
#[path = "stage_b_notes.rs"]
mod notes;
#[path = "stage_b_plain.rs"]
mod plain;
#[path = "stage_b_prune.rs"]
mod prune;
#[path = "stage_b_reported_openers.rs"]
mod reported_openers;
#[path = "stage_b_siblings.rs"]
mod siblings;
#[path = "stage_b_sign_key.rs"]
mod sign_key;
#[path = "stage_b_signs.rs"]
mod signs;
#[path = "table_cert.rs"]
mod table_cert;
use losses::report_losses;
use siblings::repair_before_siblings;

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
    w.settlement.losses_above = w.sp.losses.len();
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
    w.waiting = WaitingSteps::default();
    let end = group_end(w, children(doc), from);
    let group = children(doc).slice(from, end).unwrap_or_else(Arr::empty);
    StageB::new(w, (doc, group, first), reads).run();
    end
}

struct Choices<'t> {
    direct: Vec<(N<'t>, usize)>,
    reported: Vec<(N<'t>, usize)>,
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
    /// How often the group was written.
    writes: usize,
}

impl<'w, 't, 'r> StageB<'w, 't, 'r> {
    fn new(
        w: &'w mut Writer<'t>,
        (doc, group, first): (N<'t>, Arr<'t>, bool),
        reads: GroupReads<'r>,
    ) -> Self {
        Self {
            reported: w.sp.losses.len(),
            w,
            doc,
            group,
            first,
            round: reads.round(),
            restart: None,
            restarted: false,
            context_blank: false,
            writes: 0,
        }
    }

    fn write(&mut self) {
        self.writes += 1;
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
        // C2-W-117: such a break is lost in every write, so no other write of the tree is worth a try.
        self.w.settlement.unreadable_break |=
            self.w.authored.is_none() && super::check::holds_unreadable_break(self.w, self.group);
        self.bare_note_carets();
        self.place_alts();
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
        let spelled = bare.asks_nothing().then(|| self.w.lines.clone());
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
        self.write();
        if spelled.is_some_and(|lines| lines == self.w.lines)
            && self.settles_bare(&bare, start_losses)
        {
            return;
        }
        self.bulk_and_fallback(&bare, &choices, &original, original_losses);
    }

    /// C2-W-117: a bare spelling that asks for nothing differs only at the losses its write reported. Called where the
    /// bulk candidate is that spelling again.
    fn settles_bare(&mut self, bare: &Check<'t>, start_losses: usize) -> bool {
        let is_explained = self.w.sp.losses.len() > start_losses;
        if self.w.authored.is_some() || !is_explained || !bare.asks_nothing() {
            return false;
        }
        let read = self.round.last;
        let at = (self.doc, self.group);
        report_losses(self.w, at, bare, bare, read, self.reported);
        true
    }

    fn bulk_and_fallback(
        &mut self,
        bare: &Check<'t>,
        choices: &Choices<'t>,
        original: &SavedGroup<'t>,
        losses: usize,
    ) {
        if !self.may_parse() {
            return;
        }
        let candidate = self.bulk_candidate();
        let mut verified = self.compare();
        if self.round.equal {
            // CC-9233: a text of blanks alone leaves the lines as they would be without it.
            if verified
                .unread_content()
                .any(|node| !losses::is_blank_text(node))
            {
                self.take_reported_openers(&verified, choices, original, losses);
            }
            return;
        }
        if self.settles_bulk(&verified) {
            return;
        }
        // A proposed bulk opener escape can expose a closer of its enclosing pair. That closer belongs to the
        // bulk candidate under C2-W-088, before an authored-source fallback can keep the earlier spelling.
        if self.exposed_closers_read_back(&verified) {
            return;
        }
        let repeatable = verified.constructs.is_empty() && self.is_again(&candidate);
        // A kind in the candidate can repair its dependent closer.
        if !verified.constructs.is_empty() {
            brackets::drop_behind_except_backticks(&mut verified);
            super::check::drop_early_trials(&mut verified);
            super::check::drop_dependent_trials(&mut verified);
        }
        let failed = (&verified, repeatable.then_some(&candidate));
        self.fallback(bare, failed, choices, original, losses);
    }

    /// C2-W-088, C2-W-117: a bulk candidate that differs only at the losses its write reported reads back as far as any
    /// spelling can, so it keeps every escape of its kinds.
    fn settles_bulk(&mut self, verified: &Check<'t>) -> bool {
        let is_explained = self.w.sp.losses.len() > self.reported;
        if self.w.authored.is_some() || !is_explained || !verified.misses_only_reported(self.w) {
            return false;
        }
        let at = (self.doc, self.group);
        report_losses(
            self.w,
            at,
            verified,
            verified,
            self.round.last,
            self.reported,
        );
        true
    }

    fn exposed_closers_read_back(&mut self, verified: &Check<'t>) -> bool {
        let freed: Vec<_> = (verified.escapes.iter().copied())
            .filter(|(node, at)| verified.closers.contains(&(id(*node), *at)))
            .collect();
        if freed.is_empty() || !self.exposes_closers(&freed) {
            return false;
        }
        for &(node, at) in &freed {
            self.w.add_escape(node, at);
        }
        self.write();
        if !self.may_parse() {
            return true;
        }
        self.compare();
        if self.round.equal {
            self.prune_verified_carets(&freed);
        }
        self.round.equal
    }

    /// C2-W-088: a closer exposed by escaping a potential opener earlier in
    /// its text belongs to the bulk candidate. A sibling's independent
    /// repair belongs to the reported-openers-only fallback, as does a freed `]`.
    fn exposes_closers(&self, freed: &[(N<'_>, usize)]) -> bool {
        let mut first = HashMap::new();
        for &(node, at) in &self.w.reported.openers {
            let start = first.entry(node).or_insert(at);
            *start = (*start).min(at);
        }
        freed.iter().all(|(node, at)| {
            text(*node).as_bytes().get(*at) != Some(&byte::RBRACKET)
                && first.get(&id(*node)).is_some_and(|start| start < at)
        })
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

    fn fallback(
        &mut self,
        bare: &Check<'t>,
        (verified, bulk): (&Check<'t>, Option<&FailedBulk<'t>>),
        choices: &Choices<'t>,
        original: &SavedGroup<'t>,
        losses: usize,
    ) {
        // C2-B-067, C2-W-124: a lost list or a node over a blank line never reads back, so its group is settled where every
        // text of it does.
        let loses_text = (verified.losses.iter()).any(|(node, _)| kind(*node) == NodeKind::Text);
        if verified.text_only > 0 && verified.changes() == 0 && !loses_text {
            let read = self.round.last;
            report_losses(
                self.w,
                (self.doc, self.group),
                verified,
                verified,
                read,
                self.reported,
            );
            return;
        }
        if self.settle_note_form() {
            return;
        }
        original.clone().restore(self.w, losses, self.group);
        self.apply_fallback(verified, choices);
        let is_repeated = self.write_unless_repeated(bulk);
        if !self.may_parse() {
            return;
        }
        let other;
        let fallback = if is_repeated {
            self.charge_repeated();
            verified
        } else {
            other = self.compare();
            &other
        };
        if self.round.equal {
            self.prune_verified_carets(&verified.escapes);
            return;
        }
        if self.escape_lone_carets_early(original, losses) {
            return;
        }
        if !fallback.is_stray_code() && self.plain_fallback(fallback, verified) {
            return;
        }
        if self.note_now_or_later(original) {
            return;
        }
        // A repair can hide a loss from the rounds before the fallback.
        let hidden = bare.losses.is_empty() && verified.losses.is_empty();
        // C2-W-117: what an earlier spelling lost reads back where the written one settles without it.
        let (bare, verified) = if fallback.is_settled() && !fallback.losses.is_empty() {
            (fallback, fallback)
        } else if hidden {
            (bare, fallback)
        } else {
            (bare, verified)
        };
        report_losses(
            self.w,
            (self.doc, self.group),
            bare,
            verified,
            self.round.last,
            self.reported,
        );
        // The authored blocks start from the candidate as it is.
        if self.w.authored.is_none() {
            self.prune_dollar_escapes();
        }
    }

    /// The plain fallback of C2-W-088, or its state for after the authored-block fallback. True where the group is
    /// settled here. It keeps only what reads back, so a group that never does skips it.
    fn plain_fallback(&mut self, failed: &Check<'t>, bulk: &Check<'t>) -> bool {
        let plain = PlainFallback::new(self.w, self.group, failed, bulk);
        if self.w.authored.is_some() || self.w.facts.is_some() {
            self.w.waiting.plain = plain;
            return false;
        }
        let at = (self.doc, self.group, self.first);
        plain.is_some_and(|plain| plain.run(self.w, at, &mut self.round) != Outcome::Failed)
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

fn collapsed_reference_texts(group: Arr<'_>) -> HashSet<usize> {
    texts_inside(group, |node| {
        matches!(kind(node), NodeKind::Link | NodeKind::Image) && grammar::content_label(node)
    })
}

/// The texts of the group with an ancestor for which `holds` is true.
pub(super) fn texts_inside<'t>(group: Arr<'t>, holds: impl Fn(N<'t>) -> bool) -> HashSet<usize> {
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

/// The extensions among the losses from `before` on whose fallback is written in place of their source.
fn written_fallbacks(w: &Writer<'_>, before: usize) -> HashSet<usize> {
    let losses = w.sp.losses.iter().skip(before);
    losses
        .filter(|loss| loss.holds_fallback)
        .filter_map(|loss| loss.node)
        .collect()
}

/// C2-W-117: whether the marks of `node` are left out because nothing in them is written, which no loss below it names.
fn has_empty_marks(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Heading | NodeKind::DefinitionTerm => inline::is_blank_content(children(node)),
        _ => inline::holds_nothing(node),
    }
}

/// Whether the loss of `node` is no loss of what it holds: C2-A-175 wrappers, a snippet without a value (C2-B-236), an
/// extension that is written as its fallback, and what is left out or not read.
fn loses_own_structure(w: &Writer<'_>, node: V<'_>) -> bool {
    super::check::has_no_spelling(w, node)
        || super::snippet_lines::is_unwritten(node)
        || has_empty_marks(node)
        || super::note_pairs::writes_fallback(node)
        || w.read_forms.unread.contains(&id(node))
}

fn narrow_losses(w: &mut Writer<'_>, group: Arr<'_>, before: usize) {
    if w.sp.losses.len() == before {
        return;
    }
    let lost: AddrSet<_> =
        w.sp.losses
            .get(before..)
            .unwrap_or(&[])
            .iter()
            .filter_map(|loss| loss.node)
            .collect();
    let fallbacks = written_fallbacks(w, before);
    let mut drop = AddrSet::default();
    let mut within = AddrMap::default();
    let mut nodes: Vec<_> = group.iter().map(|node| (node, false)).collect();
    while let Some((node, seen)) = nodes.pop() {
        if !seen {
            nodes.push((node, true));
            super::node::for_each_slot(node, false, &mut |slot, _, _| {
                nodes.extend(slot.iter().map(|child| (child, false)));
            });
            continue;
        }
        let below = losses::below(node, &within);
        // `report_line_ends` reports what is unread behind this.
        let is_lost = lost.contains(&id(node)) || w.sources.unread.contains_key(&id(node));
        if lost.contains(&id(node))
            && below.covers(node)
            && !fallbacks.contains(&id(node))
            && !loses_own_structure(w, node)
        {
            drop.insert(id(node));
        }
        within.insert(id(node), below.with(w, node, is_lost));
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
        // to the plain fallback, after the authored block has had its turn.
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
pub(super) fn fits_budget(w: &Writer<'_>, first: bool) -> bool {
    let charge = usize::from(!first) + w.lines.iter().map(|line| line.len() + 1).sum::<usize>();
    budget_covers(w, charge)
}

/// C2-W-133: whether the work budget still covers parses of `chars` characters.
pub(super) fn budget_covers(w: &Writer<'_>, chars: usize) -> bool {
    w.work_chars.saturating_add(chars) <= w.work_limit.min(w.work_cap)
}
