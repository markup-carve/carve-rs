//! C2-H-205: the losses of the profile and of the export in one record, in the order in which the export reaches
//! their nodes. The profile reads the whole tree before the export starts.

use super::Target;
use crate::api::Entry;

/// The slot of a caption that is written behind the content of its host.
const BEHIND: usize = 3;

/// What the kind of a node says about the place of its slots.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    /// Written behind its caption as a panel of a figure group.
    Host,
    Group,
    Div,
    /// A div that the Markdown export writes as a table, with its title as the caption.
    Table,
    Note,
}

impl Kind {
    pub fn of(kind: &str) -> Self {
        match kind {
            "paragraph" | "code_block" | "block_quote" => Self::Host,
            "figure_group" => Self::Group,
            "footnote" => Self::Note,
            "div" => Self::Div,
            _ => Self::Plain,
        }
    }

    /// The kind in this export; `is_table` tells whether the Markdown export writes such a div as a table.
    pub fn at(self, target: Target, is_table: impl FnOnce() -> bool) -> Self {
        if self == Self::Div && target == Target::Markdown && is_table() {
            return Self::Table;
        }
        self
    }
}

/// The place of a node in the order of the export: the slot and the index of each step down to it. The first step
/// tells the body of the document from its notes, which the export writes last.
#[derive(Clone)]
pub(super) struct Order {
    steps: Vec<usize>,
    /// The slot of the caption of the node.
    caption: usize,
}

impl Order {
    /// The place of the node at `path`. `kinds` holds the nodes above it, and itself where its own caption matters.
    pub fn read(target: Target, kinds: &[Kind], path: &str) -> Self {
        let mut steps = vec![0];
        let mut kinds = kinds.iter().copied();
        // Whether the list being read holds the panels of a figure group.
        let mut panels = false;
        let mut in_slots = false;
        let caption = |kind: Kind, panels: bool| {
            let first = (panels && kind == Kind::Host)
                || (kind == Kind::Group && target != Target::Markdown);
            if first { 0 } else { BEHIND }
        };
        for step in path.split('/').skip(1) {
            if let Ok(index) = step.parse() {
                steps.push(index);
                continue;
            }
            let kind = kinds.next().unwrap_or(Kind::Plain);
            if step == "slots" {
                in_slots = true;
                continue;
            }
            steps.push(if step == "caption" {
                // Plain text and ANSI write the caption of a claimed list table before its fallback.
                let first = in_slots && target != Target::Markdown;
                if first { 1 } else { caption(kind, panels) }
            } else {
                slot_step(step, kind)
            });
            in_slots = false;
            panels = kind == Kind::Group && step == "children";
            if kind == Kind::Note
                && let Some(section) = steps.first_mut()
            {
                *section = 1;
            }
        }
        let caption = caption(kinds.next().unwrap_or(Kind::Plain), panels);
        Self { steps, caption }
    }

    /// Where the caption of the node starts.
    pub fn at_caption(&self) -> Self {
        let mut at = self.clone();
        at.steps.push(self.caption);
        at
    }

    /// Between the caption and the content of a panel.
    pub fn past_caption(&self) -> Self {
        let mut at = self.at_caption();
        at.steps.push(usize::MAX);
        at
    }

    /// Behind all content of the node.
    pub fn at_end(&self) -> Self {
        let mut at = self.clone();
        at.steps.push(usize::MAX);
        at
    }
}

/// The place of a slot among those of its node, the caption aside.
fn slot_step(slot: &str, kind: Kind) -> usize {
    match slot {
        "title" | "prefix" | "base" if kind != Kind::Table => 1,
        "title" | "short" | "suffix" | "longDescription" => BEHIND,
        _ => 2,
    }
}

/// A loss and the place where the export reaches its node.
pub(super) struct Reached {
    pub entry: Entry,
    pub order: Order,
}

/// Sorts what the profile lost by the place in the export.
pub(super) fn sort(losses: &mut [Reached]) {
    losses.sort_by(|a, b| a.order.steps.cmp(&b.order.steps));
}

/// One record of the sorted losses of the profile and of those the export `written`, which keep their order. A loss
/// of the profile stands before the first entry that the export reaches later.
pub(super) fn merged(
    profile: Vec<Reached>,
    written: impl Iterator<Item = (Entry, Option<Order>)>,
) -> Vec<Entry> {
    let mut out = Vec::with_capacity(profile.len());
    let mut profile = profile.into_iter().peekable();
    for (entry, order) in written {
        if let Some(order) = order {
            while let Some(loss) = profile.next_if(|loss| loss.order.steps < order.steps) {
                out.push(loss.entry);
            }
        }
        out.push(entry);
    }
    out.extend(profile.map(|loss| loss.entry));
    out
}
