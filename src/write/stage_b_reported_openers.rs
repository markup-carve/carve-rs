//! The spelling with the reported openers alone, for a group whose bulk candidate reads back but for lost blanks.

use super::super::inline::code_behind;
use super::super::node::{N, descendants, id, kind, text};
use super::super::state::Writer;
use super::{Check, Choices, SavedGroup, StageB};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::byte;
use std::collections::HashMap;

impl<'t> StageB<'_, 't, '_> {
    /// C2-W-088, C2-W-124: a group with a text that loses only its first blanks takes the escapes of the reported openers
    /// alone where those are enough, and the bulk candidate just written where they are not. The text is reported either
    /// way.
    pub(super) fn take_reported_openers(
        &mut self,
        verified: &Check<'t>,
        choices: &Choices<'t>,
        original: &SavedGroup<'t>,
        losses: usize,
    ) {
        let bulk = SavedGroup::new(self.w, self.group);
        let read = self.round.last;
        original.clone().restore(self.w, losses, self.group);
        self.apply_fallback(verified, choices);
        self.write();
        if self.may_parse() {
            let check = self.compare();
            if self.round.equal
                || (misses_only_blank_texts(self.w, &check)
                    && holds_nodes_of(self.round.last, read))
                || self.escapes_exposed_backticks(&check)
            {
                return;
            }
        }
        bulk.restore(self.w, losses, self.group);
        self.write();
        self.round.equal = true;
    }

    /// C2-W-088: whether the group reads back once the closers that the escaped openers left open are escaped too.
    fn escapes_exposed_backticks(&mut self, check: &Check<'t>) -> bool {
        if !check.asks_only_backticks() {
            return false;
        }
        for &(node, at) in &check.escapes {
            self.w.add_escape(node, at);
        }
        self.write();
        self.may_parse() && {
            self.compare();
            self.round.equal
        }
    }
}

impl<'t> Check<'t> {
    /// The nodes of `unread` in the content of a block, without the comments in front of the rows of a table.
    pub(super) fn unread_content(&self) -> impl Iterator<Item = N<'t>> {
        let nodes = self.unread.iter().map(|(node, _)| *node);
        nodes.filter(|node| kind(*node) != NodeKind::Comment)
    }

    /// carve#8862: whether `stray_code` escapes the backticks beside a node that is lost.
    pub(super) fn is_stray_code(&self) -> bool {
        self.unread_content().next().is_some() && self.asks_only_backticks()
    }

    /// Whether the escapes that are missing all stand before backticks.
    pub(super) fn asks_only_backticks(&self) -> bool {
        !self.escapes.is_empty() && self.escapes.iter().all(is_backtick)
    }
}

/// Whether `check` asks for nothing but backticks in texts that lost their blanks. carve#6451 (option 1): the code span
/// that such a text then holds is reported with it.
fn misses_only_blank_texts(w: &Writer<'_>, check: &Check<'_>) -> bool {
    let is_reported = |node: N<'_>| w.sources.unread.contains_key(&id(node));
    let is_span = |(node, at): &(N<'_>, usize)| {
        let ticks = text(*node).get(*at..).unwrap_or_default();
        let run = ticks.len() - ticks.trim_start_matches('`').len();
        code_behind(text(*node), *at) > at + run
    };
    !check.escapes.is_empty()
        && check.forms.is_empty()
        && (check.escapes.iter())
            .all(|place| is_reported(place.0) && is_backtick(place) && is_span(place))
        && check.losses.iter().all(|(node, _)| is_reported(*node))
}

fn is_backtick((node, at): &(N<'_>, usize)) -> bool {
    text(*node).as_bytes().get(*at) == Some(&byte::TICK)
}

/// Whether the parse `read` holds each node of the parse `full`, whatever texts and code spans it holds besides.
fn holds_nodes_of<'v>(read: Option<V<'v>>, full: Option<V<'v>>) -> bool {
    let (Some(read), Some(full)) = (read, full) else {
        return false;
    };
    let mut counts: HashMap<_, usize> = HashMap::new();
    let nodes = |doc| {
        let mut nodes = Vec::new();
        descendants(doc, &mut nodes);
        nodes.retain(|node| kind(*node) != NodeKind::Text);
        nodes
    };
    for node in nodes(read) {
        *counts.entry((kind(node), text(node))).or_default() += 1;
    }
    nodes(full).into_iter().all(|node| {
        let left = counts.get_mut(&(kind(node), text(node)));
        left.is_some_and(|left| {
            let is_left = *left > 0;
            *left = left.saturating_sub(1);
            is_left
        })
    })
}
