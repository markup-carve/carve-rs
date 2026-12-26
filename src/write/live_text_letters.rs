//! The letters of a tree in document order. The last ones before a code span tell where it stands in the tree.

use super::order::Order;
use super::places::{SpelledKeys, spelled_keys};
use super::{CONTEXT, Construct, Part, spelling_of};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::inline::is_inline_node;
use crate::write::node::{kind, list, s, ty};
use std::ops::Range;
use std::rc::Rc;

/// A node on the way to the last one.
#[derive(Debug)]
struct Open {
    /// The index of the node in document order.
    place: usize,
    /// The slot that the node stands in, unless it is one of the children.
    slot: Option<usize>,
    /// The last letters before the node.
    before: Rc<str>,
    is_inline: bool,
    /// The constructs of the node.
    found: Range<usize>,
}

/// Stands in a run of texts for a construct that it spells: read as markup it has no letters.
const SPELLED: char = '\u{1}';

#[derive(Debug, Default)]
pub(super) struct Letters {
    pub(super) order: Order,
    /// The last letters.
    tail: Vec<char>,
    open: Vec<Open>,
    /// The last run of texts if it can spell a construct, and how much of it is added.
    run: Option<String>,
    added: usize,
    /// The keys of the constructs that the run spells, the next one last.
    spelled: Vec<Vec<String>>,
}

/// What `node` shows by itself.
fn shown_of(node: V<'_>) -> &str {
    let shown = match ty(node) {
        "comment" => None,
        "citation_group" => s(node, "raw"),
        "image" => s(node, "alt"),
        "mention" => s(node, "target"),
        "tag" | "symbol" => s(node, "name"),
        _ => s(node, "value"),
    };
    shown.unwrap_or_default()
}

impl Letters {
    /// Enters `node`, whose constructs are `found`. `run` is the run of texts that it starts.
    pub(super) fn enter(
        &mut self,
        node: V<'_>,
        (place, slot): (usize, Option<usize>),
        run: Option<&str>,
        (found, constructs): (Range<usize>, &[Construct]),
    ) {
        if let Some(slot) = slot {
            self.order.enter_slot(slot);
        }
        let is_inline = is_inline_node(kind(node));
        if !is_inline {
            self.mark(constructs.get(found.clone()).unwrap_or_default());
        }
        self.open.push(Open {
            place,
            slot,
            before: self.trail(),
            is_inline,
            found,
        });
        let shown = shown_of(node);
        let run = if ty(node) == "text" { run } else { Some(shown) };
        // A run of texts goes on behind a node that shows nothing.
        if let Some(run) = run.filter(|run| !run.is_empty()) {
            self.read(run);
        }
        // The writer copies the source of a citation, so what it spells is no text.
        let is_copied = ty(node) == "citation_group";
        self.add(shown, is_copied.then_some((place, kind(node))));
    }

    /// Leaves each open node below `above`. Attributes stand behind an inline node and before a block.
    pub(super) fn leave(&mut self, above: Option<usize>, constructs: &mut [Construct]) {
        while let Some(node) = self.open.pop_if(|node| Some(node.place) != above) {
            let trail = if node.is_inline {
                self.trail()
            } else {
                node.before
            };
            let found = constructs.get_mut(node.found).unwrap_or_default();
            for construct in &mut *found {
                construct.trail = Rc::clone(&trail);
            }
            if node.is_inline {
                self.mark(found);
            }
            if let Some(slot) = node.slot {
                self.order.leave_slot(slot);
            }
        }
    }

    fn trail(&self) -> Rc<str> {
        Rc::from(self.tail.iter().collect::<String>())
    }

    fn mark(&mut self, found: &[Construct]) {
        for construct in found {
            if !matches!(construct.part, Part::Code | Part::Node) {
                let key = spelling_of(construct).to_string();
                let kind = NodeKind::from_name(&construct.ty);
                self.order.mark(key, Some((construct.place, kind)));
            }
        }
    }

    /// Reads what `value`, which starts here, spells.
    fn read(&mut self, value: &str) {
        self.run = None;
        self.added = 0;
        self.spelled.clear();
        if !may_spell(value) {
            return;
        }
        let mut run = String::with_capacity(value.len());
        let mut from = 0;
        for SpelledKeys { keys, at, end } in spelled_keys(value) {
            if at < from {
                if let Some(last) = self.spelled.last_mut() {
                    last.extend(keys);
                }
                continue;
            }
            let before = value.get(from..at).unwrap_or_default();
            run.extend(before.chars().map(without_spelled));
            run.push(SPELLED);
            run.extend(std::iter::repeat_n(' ', end - at - 1));
            self.spelled.push(keys);
            from = end;
        }
        let rest = value.get(from..).unwrap_or_default();
        run.extend(rest.chars().map(without_spelled));
        self.run = Some(run);
        self.spelled.reverse();
    }

    /// Adds `value`, the next part of the run. What it spells belongs to `owner`, or to the text.
    fn add(&mut self, value: &str, owner: Option<(usize, NodeKind)>) {
        let Some(run) = self.run.take() else {
            self.add_letters(value);
            return;
        };
        let end = self.added + value.len();
        let part = run.get(self.added..end).unwrap_or_default();
        for (index, part) in part.split(SPELLED).enumerate() {
            let spelled = (index > 0).then(|| self.spelled.pop()).flatten();
            for key in spelled.unwrap_or_default() {
                self.order.mark(key, owner);
            }
            self.add_letters(part);
        }
        self.added = end;
        self.run = Some(run);
    }

    fn add_letters(&mut self, value: &str) {
        let letters = || value.chars().filter(|c| c.is_alphanumeric());
        self.order.add(letters());
        let last: Vec<char> = letters().rev().take(CONTEXT).collect();
        self.tail.extend(last.iter().rev());
        let extra = self.tail.len().saturating_sub(CONTEXT);
        self.tail.drain(..extra);
    }

    pub(super) fn behind(&self, start: usize) -> String {
        self.order.letters_behind(start, CONTEXT).iter().collect()
    }
}

/// Whether `value` has what each spelled construct holds.
fn may_spell(value: &str) -> bool {
    value.contains(['<', '{']) || value.contains("](") || value.contains("`=")
}

const fn without_spelled(c: char) -> char {
    if c == SPELLED { ' ' } else { c }
}

/// Joins the texts of `nodes` and adds each run to `runs`. Gives the index of the run that each node starts. What reads as
/// nothing stands in a run too.
pub(super) fn runs_of(nodes: Arr<'_>, runs: &mut Vec<String>) -> Vec<Option<usize>> {
    let mut is_open = false;
    let mut starts = Vec::new();
    for node in nodes {
        let is_text = ty(node) == "text";
        let is_first = is_text && !is_open;
        if is_first {
            runs.push(String::new());
        }
        if is_text && let Some(run) = runs.last_mut() {
            run.push_str(s(node, "value").unwrap_or_default());
        }
        let is_nothing = ty(node) == "comment" || list(node, "children").is_some_and(Arr::is_empty);
        is_open = is_text || (is_open && is_nothing);
        starts.push(is_first.then(|| runs.len() - 1));
    }
    starts
}
