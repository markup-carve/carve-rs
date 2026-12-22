//! C2-H-205: the losses of the profile and of the export in one record, in the order in which the export reaches
//! their nodes. The profile reads the whole tree before the export starts.

use super::Target;
use crate::api::Entry;

/// The slot of a caption that is written behind the content of its host.
const BEHIND: usize = 3;

/// The place of a node in the order of the export: the slot and the index of each step down to it. The first step
/// tells the body of the document from its notes, which the export writes last.
#[derive(Clone)]
pub(super) struct Order {
    target: Target,
    steps: Vec<usize>,
    /// The slot of the caption of the node last entered.
    caption: usize,
    /// Whether the list being read holds the panels of a figure group.
    panels: bool,
}

/// Where the export writes the slots of one node.
#[derive(Clone, Copy)]
pub(super) struct Slots {
    title: usize,
    caption: usize,
    group: bool,
    note: bool,
}

/// What [`Order::leave`] puts back.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    len: usize,
    panels: bool,
    section: usize,
}

impl Order {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            steps: vec![0],
            caption: BEHIND,
            panels: false,
        }
    }

    /// Reads where the slots of a node of this kind stand, which the walk enters next. `as_table` tells whether the
    /// Markdown export writes such a div as a table.
    pub fn slots_of(&mut self, kind: &str, as_table: impl FnOnce() -> bool) -> Slots {
        let group = kind == "figure_group";
        // A panel is written behind its caption, and the text exports write a group that way too.
        let panel = self.panels && matches!(kind, "paragraph" | "code_block" | "block_quote");
        let first = panel || (group && self.target != Target::Markdown);
        let table = kind == "div" && self.target == Target::Markdown && as_table();
        self.caption = if first { 0 } else { BEHIND };
        Slots {
            // The title of such a div is the caption of its table.
            title: if table { BEHIND } else { 1 },
            caption: self.caption,
            group,
            note: kind == "footnote",
        }
    }

    /// Where the caption of the node last entered starts.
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

    /// Behind all content of the node last entered.
    pub fn at_end(&self) -> Self {
        let mut at = self.clone();
        at.steps.push(usize::MAX);
        at
    }

    pub fn enter_slot(&mut self, slots: Slots, key: &str) -> Mark {
        let mark = self.mark();
        self.steps.push(match key {
            "title" | "prefix" | "base" => slots.title,
            "caption" => slots.caption,
            "short" | "suffix" | "longDescription" => BEHIND,
            _ => 2,
        });
        self.panels = slots.group && key == "children";
        if slots.note
            && let Some(section) = self.steps.first_mut()
        {
            *section = 1;
        }
        mark
    }

    pub fn enter_item(&mut self, index: usize) -> Mark {
        let mark = self.mark();
        self.steps.push(index);
        mark
    }

    pub fn leave(&mut self, mark: Mark) {
        self.steps.truncate(mark.len);
        self.panels = mark.panels;
        if let Some(section) = self.steps.first_mut() {
            *section = mark.section;
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            len: self.steps.len(),
            panels: self.panels,
            section: self.steps.first().copied().unwrap_or(0),
        }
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
