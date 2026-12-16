//! C2-T-067: expand a failed cell edit to its authored pipe row.
use super::{SourceEdit, SourceSnapshot, Tree};
use crate::ast::owned::Node;
use std::{collections::HashMap, ops::Range};

struct Rows<'a> {
    bytes: &'a [u8],
    continued: HashMap<&'a str, Range<usize>>,
}

impl<'a> Rows<'a> {
    fn new(bytes: &'a [u8], layout: Option<&'a crate::api::SourceLayout>) -> Self {
        let continued = layout
            .and_then(|l| l.record())
            .into_iter()
            .flat_map(|record| &record.nodes)
            .filter(|entry| entry.continuation_lines.is_some())
            .map(|entry| (entry.path.as_str(), entry.start_offset..entry.end_offset))
            .collect();
        Self { bytes, continued }
    }

    fn range(&self, node: &Node, path: &str) -> Option<Range<usize>> {
        let range = node
            .pos()
            .map(|pos| pos.start()..pos.end())
            .or_else(|| self.continued.get(path).cloned())?;
        (self.bytes.get(range.start) == Some(&b'|')).then_some(range)
    }

    // Comments are siblings in the tree, but may be inside the row's byte range.
    fn comments(&self, range: &Range<usize>, siblings: &[Node]) -> Option<String> {
        let mut text = String::new();
        for sibling in siblings {
            let Node::Comment(comment) = sibling else {
                break;
            };
            let pos = comment.pos.as_ref()?;
            if pos.end() > range.end {
                break;
            }
            let mut start = pos.start();
            let prefix = self.bytes.get(range.start..start)?;
            start -= prefix
                .iter()
                .rev()
                .take_while(|b| matches!(b, b' ' | b'\t' | b'>'))
                .count();
            if self.bytes.get(start.checked_sub(1)?) == Some(&b'\n') {
                start -= 1;
            }
            if self.bytes.get(start.checked_sub(1)?) == Some(&b'\r') {
                start -= 1;
            }
            text.push_str(std::str::from_utf8(self.bytes.get(start..pos.end())?).ok()?);
        }
        Some(text)
    }
}

struct Planner<'a> {
    source: Rows<'a>,
    written: Rows<'a>,
    edits: Vec<SourceEdit>,
}

impl Planner<'_> {
    fn block(&mut self, old: &Node, new: &Node, index: usize, try_leaf: bool) -> Option<bool> {
        let checkpoint = self.edits.len();
        if try_leaf && super::leaf_node_edits(old, new, 0, &mut self.edits) {
            return Some(false);
        }
        self.edits.truncate(checkpoint);
        if let (Some(left), Some(right)) = (old.children(), new.children())
            && self
                .walk(left, right, &format!("/children/{index}"), 1)
                .is_some()
            && self.edits.len() > checkpoint
        {
            return Some(true);
        }
        self.edits.truncate(checkpoint);
        self.edits.extend(super::block_edits(
            self.source.bytes,
            self.written.bytes,
            old,
            new,
        )?);
        Some(false)
    }

    fn walk(&mut self, old: &[Node], new: &[Node], path: &str, depth: usize) -> Option<()> {
        if depth > crate::resolve::WALK_CAP || old.len() != new.len() {
            return None;
        }
        for (index, (a, b)) in old.iter().zip(new).enumerate() {
            if let (Node::TableRow(_), Node::TableRow(_)) = (a, b) {
                if !same_row(a, b) {
                    let path = format!("{path}/children/{index}");
                    let before = self.source.range(a, &path)?;
                    let after = self.written.range(b, &path)?;
                    let replacement = self.replacement(
                        &before,
                        old.get(index + 1..)?,
                        after,
                        new.get(index + 1..)?,
                    )?;
                    self.edits.push(SourceEdit {
                        start_offset: before.start,
                        end_offset: before.end,
                        replacement,
                    });
                }
            } else if let (Some(left), Some(right)) = (a.children(), b.children()) {
                self.walk(left, right, &format!("{path}/children/{index}"), depth + 1)?;
            }
        }
        Some(())
    }

    fn replacement(
        &self,
        before: &Range<usize>,
        old: &[Node],
        after: Range<usize>,
        new: &[Node],
    ) -> Option<String> {
        let mut row = std::str::from_utf8(self.written.bytes.get(after.clone())?)
            .ok()?
            .to_owned();
        let comments = self.source.comments(before, old)?;
        let enclosed = self.written.comments(&after, new)?;
        if enclosed.is_empty() {
            row.push_str(&comments);
        } else if !comments.is_empty() {
            // The final row can have a writer-added continuation after its comments.
            let at = row.rfind(&enclosed)?;
            row.replace_range(at..at + enclosed.len(), &comments);
        }
        Some(row)
    }
}

fn same_row(a: &Node, b: &Node) -> bool {
    fn authored(node: &Node) -> Node {
        let mut row = node.clone();
        crate::api::clear_node_positions(&mut row);
        if let Node::TableRow(row) = &mut row {
            for cell in &mut row.children {
                if let Node::TableCell(cell) = cell {
                    cell.rowspan = None;
                    cell.colspan = None;
                }
            }
        }
        row
    }
    authored(a) == authored(b)
}

pub(super) fn edits(
    snapshot: &SourceSnapshot,
    written: &str,
    parsed: &Tree,
) -> Option<Vec<SourceEdit>> {
    let old = &snapshot.tree().document().children;
    let new = &parsed.document().children;
    if old.len() != new.len() || !written.contains('|') {
        return None;
    }
    let layout = if written.contains('+') {
        Some(crate::api::SourceLayout::built(
            crate::api::layout::build(written, parsed, crate::api::Input::Text(written)).ok()?,
        ))
    } else {
        None
    };
    let mut planner = Planner {
        source: Rows::new(snapshot.source(), Some(&snapshot.parsed.layout)),
        written: Rows::new(written.as_bytes(), layout.as_ref()),
        edits: Vec::new(),
    };
    let mut expanded = false;
    for (index, (a, b)) in old.iter().zip(new.iter()).enumerate() {
        expanded |= planner.block(a, b, index, old.len() > 1)?;
    }
    expanded.then_some(planner.edits)
}
