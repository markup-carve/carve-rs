//! Choosing and carrying C2-W-088 kind escapes through the fallback.

use super::comments::escape_comment_text;
use super::{
    AddrSet, Arr, Check, Choices, N, NodeKind, StageB, apply_candidate, brackets,
    collapsed_reference_texts, drop_case_eight_carets, escape_kinds, id, kind,
    mark_reported_line_kinds, repair_before_siblings, repair_bracket_content, text, texts_inside,
};
use crate::write::grammar::{self, byte};
use crate::write::inline::written_slots;
use crate::write::node::{for_each_slot, has, s};
use crate::write::state::Writer;

impl<'t> Choices<'t> {
    /// A repair the bare parse asked for can wait for the kinds of the bulk candidate. Where it is part of that
    /// candidate again, the reported-openers-only one needs it too. A trial no C2-W-125 row asked for stays out, but for
    /// a `]` without a bracket of its own text before it.
    fn keep_asked(&mut self, asked: &[(N<'t>, usize)], bulk: &Check<'t>) {
        let key = |(node, at): &(N<'t>, usize)| (id(*node), *at);
        let closes = |(node, at): &(N<'t>, usize)| {
            let (before, rest) = text(*node).as_bytes().split_at(*at);
            rest.first() == Some(&byte::RBRACKET) && !before.contains(&byte::LBRACKET)
        };
        let mut wanted: AddrSet<_> = (asked.iter())
            .filter(|place| !bulk.rowless_trials.contains(&key(place)) || closes(place))
            .map(key)
            .collect();
        for place in self.direct.iter().chain(&self.reported) {
            wanted.remove(&key(place));
        }
        let kept = (bulk.escapes.iter()).filter(|place| wanted.remove(&key(place)));
        self.direct.extend(kept);
    }
}

impl<'t> StageB<'_, 't, '_> {
    pub(super) fn prepare(&mut self, bare: &mut Check<'t>, case_eight_row: bool) -> Choices<'t> {
        let stray = if case_eight_row {
            drop_stray_closers(bare, self.group)
        } else {
            Vec::new()
        };
        if !bare.constructs.is_empty() {
            brackets::drop_behind_except_backticks(bare);
            let holders: AddrSet<_> = bare.constructs.iter().map(|(node, _)| id(*node)).collect();
            // A probe escape confirmed by the whole bare parse is a reported
            // opener, not a speculative repair (C2-W-088).
            if !bare.trials.is_empty() {
                let confirmed: AddrSet<_> =
                    bare.unheld.iter().map(|(n, at)| (id(*n), *at)).collect();
                bare.trials
                    .retain(|(n, at)| !confirmed.contains(&(id(*n), *at)));
            }
            let before: AddrSet<_> = (bare.before_node.iter())
                .map(|(node, at)| (id(*node), *at))
                .filter(|(node, _)| holders.contains(node))
                .collect();
            bare.take_escapes_if(|node, at| before.contains(&(id(node), at)));
        }
        crate::write::check::drop_early_trials(bare);
        let asked = bare.escapes.clone();
        repair_bracket_content(self.w, bare, self.group);
        crate::write::check::drop_dependent_trials(bare);
        brackets::drop_literal_carets(self.w, bare);
        bare.constructs
            .retain(|(node, at)| !bare.read_on.contains(&(id(*node), *at)));
        brackets::repair_nested_closers(self.w, bare, self.group);
        repair_before_siblings(self.w, bare, self.group);
        escape_comment_text(self.w, bare, self.group);
        mark_reported_line_kinds(self.w, bare, self.group);
        let mut choices = self.initial_choices(bare);
        let given: AddrSet<_> = (choices.direct.iter())
            .map(|(node, at)| (id(*node), *at))
            .collect();
        choices.direct.extend(
            stray
                .into_iter()
                .filter(|(node, at)| !given.contains(&(id(*node), *at))),
        );
        escape_kinds(self.w, bare, self.group);
        brackets::drop_literal_carets(self.w, bare);
        let active: AddrSet<_> = bare
            .escapes
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        choices.direct.retain(|(node, at)| {
            !text(*node)
                .as_bytes()
                .get(*at)
                .is_some_and(|&m| grammar::COMMENT_MARKS.has(m))
                || active.contains(&(id(*node), *at))
        });
        repair_bracket_content(self.w, bare, self.group);
        brackets::repair_nested_closers(self.w, bare, self.group);
        apply_candidate(self.w, bare);
        drop_case_eight_carets(self.w, self.group);
        choices.keep_asked(&asked, bare);
        choices
    }

    pub(super) fn initial_choices(&self, bare: &mut Check<'t>) -> Choices<'t> {
        let reported: AddrSet<_> = bare
            .constructs
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        let choices = Choices {
            direct: bare
                .escapes
                .iter()
                .filter(|(node, at)| !reported.contains(&(id(*node), *at)))
                .copied()
                .collect(),
            reported: bare.constructs.clone(),
            rowless: if self.w.authored.is_some() {
                bare.rowless_trials.iter().copied().collect()
            } else {
                AddrSet::default()
            },
        };
        let kinds: AddrSet<_> = choices
            .reported
            .iter()
            .map(|(node, at)| (id(*node), *at))
            .collect();
        for (node, at) in &choices.direct {
            let task_kind =
                bare.boxed.is_some() && text(*node).as_bytes().get(*at) == Some(&byte::LBRACKET);
            if !kinds.contains(&(id(*node), *at))
                && !task_kind
                && !bare.line_escapes.contains(&(id(*node), *at))
                && !bare.line_kinds.contains(&(id(*node), *at))
            {
                bare.closers.insert((id(*node), *at));
            }
        }
        choices
    }

    pub(super) fn apply_fallback(&mut self, verified: &Check<'t>, choices: &Choices<'t>) {
        let mut offsets = AddrSet::default();
        let collapsed = collapsed_reference_texts(self.group);
        let commented = commented_texts(self.w, self.group);
        for (node, at) in choices
            .reported
            .iter()
            .chain(verified.constructs.iter())
            .chain(
                choices
                    .direct
                    .iter()
                    .filter(|(node, at)| !choices.rowless.contains(&(id(*node), *at))),
            )
        {
            if commented.contains(&id(*node))
                || (collapsed.contains(&id(*node))
                    && text(*node).as_bytes().get(*at) == Some(&byte::LBRACKET))
            {
                continue;
            }
            if offsets.insert((id(*node), *at)) {
                self.w.add_escape(*node, *at);
            }
        }
        for (node, at) in self.verified_repairs(verified, &collapsed) {
            if !commented.contains(&id(node)) && offsets.insert((id(node), at)) {
                self.w.add_escape(node, at);
            }
        }
        drop_case_eight_carets(self.w, self.group);
    }

    /// The repairs of the verified comparison the fallback adds beside the reported openers and direct repairs.
    pub(super) fn verified_repairs(
        &self,
        verified: &Check<'t>,
        collapsed: &AddrSet<usize>,
    ) -> Vec<(N<'t>, usize)> {
        let constructs: AddrSet<_> = verified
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

/// C2-W-125 case eight: with the early closers of a text note escaped, the brackets of a label behind it pair as in the
/// tree. The closers the bare parse asked for there wait for the fallback, except inside an inline footnote. A closer
/// that pairs with nothing gets its backslash back from the bracket repair.
fn drop_stray_closers<'t>(bare: &mut Check<'t>, group: Arr<'_>) -> Vec<(N<'t>, usize)> {
    let kept = texts_inside(group, |node| kind(node) == NodeKind::InlineFootnote);
    let mut stray = bare.closers.clone();
    stray.retain(|(node, _)| !kept.contains(node));
    bare.drop_escapes_if(|node, at| stray.contains(&(id(node), at)))
}

/// Whether a line comment stands in `group`, or an extension whose written fallback could hold one.
fn may_hold_line_comment(group: Arr<'_>) -> bool {
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(kind(node), NodeKind::Comment | NodeKind::InlineExtension) {
            return true;
        }
        for_each_slot(node, true, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

/// The texts that a line comment before them on their line takes (C2-I-024), where a backslash only changes the comment.
fn commented_texts(w: &mut Writer<'_>, group: Arr<'_>) -> AddrSet<usize> {
    let mut texts = AddrSet::default();
    if !may_hold_line_comment(group) {
        return texts;
    }
    let mut in_comment = false;
    // `None` ends the line of a content.
    let mut pending: Vec<_> = group.iter().rev().map(Some).collect();
    while let Some(step) = pending.pop() {
        let Some(node) = step else {
            in_comment = false;
            continue;
        };
        match kind(node) {
            NodeKind::SoftBreak | NodeKind::HardBreak => in_comment = false,
            // C2-B-135: percent signs are text in a line block.
            NodeKind::LineBlock => {}
            NodeKind::Comment if s(node, "form") == Some("line") => in_comment = true,
            _ if ["value", "raw"]
                .iter()
                .any(|field| s(node, field).is_some_and(|value| value.contains('\n'))) =>
            {
                in_comment = false;
            }
            NodeKind::Text => {
                if in_comment {
                    texts.insert(id(node));
                }
            }
            _ => {
                let inline = continues_line(node);
                in_comment &= inline;
                for slot in written_slots(w, node).into_iter().rev() {
                    if !inline {
                        pending.push(None);
                    }
                    pending.extend(slot.iter().rev().map(Some));
                }
            }
        }
    }
    texts
}

/// Whether a comment before the inline `node` on its line goes on into its content and behind it.
fn continues_line(node: N<'_>) -> bool {
    grammar::delimiter(kind(node)).is_some()
        || (grammar::bracket_barrier(kind(node)) && !has(node, "source"))
        || kind(node) == NodeKind::SmallCaps
}
