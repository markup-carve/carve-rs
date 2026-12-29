//! The text that a fixed document reads as code, where no fix may have changed anything.
use super::fix_references::{Region, region, visit};
use crate::ast::owned::{Document, Node};
use std::ops::Range;

/// The regions of code, raw text, math and comments, in order. None meets another.
pub(super) struct CodeText(Vec<Region>);

impl CodeText {
    pub(super) fn read(document: &Document, source: &str) -> Self {
        let mut regions = Vec::new();
        for node in &document.children {
            visit(node, &mut |node| regions.extend(content(node, source)));
        }
        regions.sort_by_key(|own| own.start);
        Self(regions)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first or the last byte of the edit is code.
    pub(super) fn meets(&self, edit: &Range<usize>) -> bool {
        self.holds(edit.start) || (edit.end > edit.start && self.holds(edit.end - 1))
    }

    fn holds(&self, offset: usize) -> bool {
        let regions = self.0.partition_point(|own| own.start <= offset);
        regions
            .checked_sub(1)
            .and_then(|last| self.0.get(last))
            .is_some_and(|own| own.end > offset)
    }
}

/// The text of a verbatim node behind its opener: a fix may edit the line of a fence, but not what follows it.
fn content(node: &Node, source: &str) -> Option<Region> {
    match node {
        Node::CodeBlock(_) | Node::RawBlock(_) => {
            let whole = region(node.pos())?;
            let mut end = whole.end;
            // The caption behind a code block is markup.
            node.for_each_child(&mut |child| {
                if matches!(child, Node::Caption(_)) {
                    end = region(child.pos()).map_or(end, |own| end.min(own.start));
                }
            });
            Some(whole.start + opener(source.get(whole.start..end)?)..end)
        }
        Node::Code(_) | Node::RawInline(_) | Node::Math(_) | Node::Comment(_) => {
            let whole = region(node.pos())?;
            Some(whole.start + 1..whole.end)
        }
        _ => None,
    }
}

/// The length of the attribute lines and the fence line that a block starts with.
fn opener(block: &str) -> usize {
    let mut at = 0;
    for line in block.split_inclusive('\n') {
        at += line.len();
        // An attribute or a comment may hold backticks too, but only behind one of these.
        let before = line.split_once("```").map(|(before, _)| before);
        if before.is_some_and(|before| !before.contains(['{', '=', '"', '\'', '%'])) {
            break;
        }
    }
    at
}
