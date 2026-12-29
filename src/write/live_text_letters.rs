//! The letters of a tree in document order. The last ones before a code span tell where it stands in the tree.

use super::losses::{Losses, shows_nothing};
use super::order::Order;
use super::places::{SpelledKeys, spelled_keys};
use super::taken::{Taken, takes_text};
use super::{CONTEXT, Construct, Part, spelling_of};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::inline::is_inline_node;
use crate::write::node::{kind, s, ty};
use std::ops::Range;
use std::rc::Rc;

/// How a node reads in the source.
#[derive(Clone, Copy)]
pub(super) enum Reads {
    /// As itself.
    Node,
    /// As text up to the end of the run with this index, which it starts.
    Run(usize),
    /// An empty code or math span that no other one joins: what stands behind it is text.
    Blank,
    /// As the body of its source, which the writer copies.
    Body,
}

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
    /// Whether an attribute behind the node reads as text.
    is_blank: bool,
    /// Whether a line comment takes the node.
    is_taken: bool,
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

/// The body of the source of `node`.
fn body_of(node: V<'_>) -> &str {
    let source = node.get("source");
    source
        .and_then(|source| s(source, "body"))
        .unwrap_or_default()
}

impl Letters {
    /// Enters `node`, whose constructs are `found`. It can start one of the `runs` of texts. What a line comment takes
    /// of it has no letters.
    pub(super) fn enter(
        &mut self,
        node: V<'_>,
        (place, slot): (usize, Option<usize>),
        (reads, runs): (Reads, &[String]),
        (found, constructs): (Range<usize>, &[Construct]),
        taken: Taken,
    ) {
        if let Some(slot) = slot {
            self.order.enter_slot(slot);
        }
        let is_inline = is_inline_node(kind(node));
        let is_taken = taken == Taken::All;
        if !is_inline && !is_taken {
            self.mark(constructs.get(found.clone()).unwrap_or_default(), false);
        }
        self.open.push(Open {
            place,
            slot,
            before: self.trail(),
            is_inline,
            is_blank: matches!(reads, Reads::Blank),
            is_taken,
            found,
        });
        let is_body = matches!(reads, Reads::Body);
        let mut shown = if is_body {
            body_of(node)
        } else {
            shown_of(node)
        };
        if is_taken && ty(node) != "text" {
            return;
        }
        match ty(node) {
            "text" => {
                if let Reads::Run(run) = reads {
                    self.read(runs.get(run).map(String::as_str).unwrap_or_default());
                }
                let (skipped, rest) = match taken {
                    Taken::Nothing => ("", shown),
                    Taken::Start(end) => shown.split_at(end),
                    Taken::All => (shown, ""),
                };
                self.skip(skipped);
                self.add(rest, None);
                shown = rest;
            }
            // The writer copies the source of a citation or an extension, so what it spells is no text.
            _ if is_body || ty(node) == "citation_group" => {
                self.read(shown);
                self.add(shown, Some((place, kind(node))));
            }
            _ => self.add_value(shown),
        }
        self.move_tail(shown);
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
            if node.is_inline && !node.is_taken {
                self.mark(found, node.is_blank);
            }
            if let Some(slot) = node.slot {
                self.order.leave_slot(slot);
            }
        }
    }

    fn trail(&self) -> Rc<str> {
        Rc::from(self.tail.iter().collect::<String>())
    }

    fn mark(&mut self, found: &[Construct], is_blank: bool) {
        for construct in found {
            if !matches!(construct.part, Part::Code | Part::Comment | Part::Node) {
                let key = spelling_of(construct).to_string();
                let kind = NodeKind::from_name(&construct.ty);
                let is_text = is_blank && construct.part == Part::Attribute;
                let owner = (!is_text).then_some((construct.place, kind));
                self.order.mark(key, owner);
            }
        }
    }

    /// Adds the value of a node. It keeps all its letters: the writer joins values, and then they spell something else.
    fn add_value(&mut self, value: &str) {
        let spelled = may_spell(value).then(|| spelled_keys(value));
        let mut from = 0;
        for SpelledKeys { keys, at, .. } in spelled.unwrap_or_default() {
            self.add_letters(value.get(from..at).unwrap_or_default());
            for key in keys {
                self.order.mark(key, None);
            }
            from = from.max(at);
        }
        self.add_letters(value.get(from..).unwrap_or_default());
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

    /// Passes `value`, the next part of the run, with what it spells.
    fn skip(&mut self, value: &str) {
        let end = self.added + value.len();
        let part = self.run.as_deref().and_then(|run| run.get(self.added..end));
        let count = part.unwrap_or_default().matches(SPELLED).count();
        self.spelled
            .truncate(self.spelled.len().saturating_sub(count));
        self.added = end;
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
        if !may_hold_letters(value) {
            return;
        }
        self.order
            .add(value.chars().filter(|c| c.is_alphanumeric()));
    }

    fn move_tail(&mut self, value: &str) {
        if !may_hold_letters(value) {
            return;
        }
        let letters = value.chars().rev().filter(|c| c.is_alphanumeric());
        let last: Vec<char> = letters.take(CONTEXT).collect();
        self.tail.extend(last.iter().rev());
        let extra = self.tail.len().saturating_sub(CONTEXT);
        self.tail.drain(..extra);
    }

    pub(super) fn behind(&self, start: usize) -> String {
        self.order.letters_behind(start, CONTEXT).iter().collect()
    }
}

/// Whether `value` is more than ASCII punctuation and blanks, which can be long runs.
fn may_hold_letters(value: &str) -> bool {
    let is_letter = |b: u8| b.is_ascii_alphanumeric() || !b.is_ascii();
    value.bytes().any(is_letter)
}

/// Whether `value` has what each spelled construct holds.
fn may_spell(value: &str) -> bool {
    let holds = |byte: u8| memchr::memchr(byte, value.as_bytes()).is_some();
    holds(b'<')
        || holds(b'{')
        || (holds(b'(') && value.contains("]("))
        || (holds(b'=') && value.contains("`="))
}

const fn without_spelled(c: char) -> char {
    if c == SPELLED { ' ' } else { c }
}

/// Joins the texts of `nodes`, adds each run to `runs`, and tells how each node reads. What reads as nothing stands in a
/// run too, unless it takes in a text.
pub(super) fn add_runs(nodes: Arr<'_>, losses: &Losses, runs: &mut Vec<String>) -> Vec<Reads> {
    let mut is_open = false;
    let mut reads = Vec::new();
    for (at, node) in nodes.iter().enumerate() {
        let is_text = ty(node) == "text";
        let is_first = is_text && !is_open;
        if is_first {
            runs.push(String::new());
        }
        if is_text && let Some(run) = runs.last_mut() {
            run.push_str(s(node, "value").unwrap_or_default());
        }
        is_open = is_text || (is_open && shows_nothing(node) && !takes_text(node, losses));
        reads.push(if is_first {
            Reads::Run(runs.len() - 1)
        } else if is_blank_span(nodes, at) {
            Reads::Blank
        } else {
            Reads::Node
        });
    }
    reads
}

/// Whether the code or math span at `at` is empty, and no other one stands beside it: the writer joins those.
fn is_blank_span(nodes: Arr<'_>, at: usize) -> bool {
    let ty_at = |at: usize| nodes.get(at).map(ty);
    let Some(node) = nodes.get(at) else {
        return false;
    };
    matches!(ty(node), "code" | "math")
        && s(node, "value") == Some("")
        && at.checked_sub(1).and_then(ty_at) != Some(ty(node))
        && ty_at(at + 1) != Some(ty(node))
}
