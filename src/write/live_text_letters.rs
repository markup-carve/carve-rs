//! The letters of a tree in document order. The last ones before a construct tell where it stands in the tree.

use super::{CONTEXT, Construct};
use crate::view::{Arr, V};
use crate::write::inline::is_inline_node;
use crate::write::node::{list, s, ty};
use std::ops::Range;
use std::rc::Rc;

/// A node on the way to the last one.
#[derive(Debug)]
struct Open {
    /// The index of the node in document order.
    place: usize,
    start: usize,
    is_inline: bool,
    /// The constructs of the node.
    found: Range<usize>,
}

#[derive(Debug, Default)]
pub(super) struct Letters {
    text: String,
    open: Vec<Open>,
}

impl Letters {
    pub(super) const fn len(&self) -> usize {
        self.text.len()
    }

    /// Enters `node`, whose constructs are `found`.
    pub(super) fn enter(&mut self, node: V<'_>, place: usize, found: Range<usize>) {
        let is_inline = is_inline_node(crate::ast::NodeKind::from_name(ty(node)));
        self.open.push(Open {
            place,
            start: self.text.len(),
            is_inline,
            found,
        });
        let shown = match ty(node) {
            "comment" => None,
            "citation_group" => s(node, "raw"),
            "mention" => s(node, "target"),
            "tag" | "symbol" => s(node, "name"),
            _ => s(node, "value"),
        };
        let shown = shown.unwrap_or_default().chars();
        self.text.extend(shown.filter(|c| c.is_alphanumeric()));
    }

    /// Leaves each open node below `above`. Attributes stand behind an inline node and before a block.
    pub(super) fn leave(&mut self, above: Option<usize>, constructs: &mut [Construct]) {
        while let Some(node) = self.open.pop_if(|node| Some(node.place) != above) {
            let end = if node.is_inline {
                self.text.len()
            } else {
                node.start
            };
            if node.found.is_empty() {
                continue;
            }
            let trail: Rc<str> = Rc::from(self.before(end));
            for construct in constructs.get_mut(node.found).into_iter().flatten() {
                construct.trail = Rc::clone(&trail);
            }
        }
    }

    pub(super) fn before(&self, end: usize) -> String {
        last(self.text.get(..end).unwrap_or_default())
    }

    pub(super) fn behind(&self, start: usize) -> String {
        let behind = self.text.get(start..).unwrap_or_default();
        behind.chars().take(CONTEXT).collect()
    }
}

/// The last letters of `value`.
pub(super) fn last(value: &str) -> String {
    let letters = value.chars().rev().filter(|c| c.is_alphanumeric());
    let mut last: Vec<char> = letters.take(CONTEXT).collect();
    last.reverse();
    last.into_iter().collect()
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
