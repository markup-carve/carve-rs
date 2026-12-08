//! The container prefixes a later line of a paragraph carries, as the facts walk descends.

use super::opener_at;
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{kind, span};

/// A container that a later line of a paragraph must carry to stand inside it.
#[derive(Clone, Copy)]
enum Prefix {
    /// The column its content starts at on its opener line: behind its `>` and one blank.
    Quote(usize),
    /// C2-B-025: an item, description or footnote body owns a line indented past its marker
    /// column, counted from the content column of the quote around it.
    Marker(usize),
}

/// The containers around the node the walk stands on, outermost first.
#[derive(Default)]
pub(super) struct Chain {
    prefixes: Vec<Prefix>,
}

impl Chain {
    /// The `>` quotes around the node.
    pub(super) fn quotes(&self) -> usize {
        self.prefixes
            .iter()
            .filter(|p| matches!(p, Prefix::Quote(_)))
            .count()
    }

    /// Enters `node`; `quote` where it is a quote whose lines carry its mark. Returns whether
    /// `node` is a container, to [`Chain::leave`] after its children.
    pub(super) fn enter(&mut self, node: V<'_>, src: &str, quote: bool) -> bool {
        let prefix = if quote {
            let at = opener_at(node, src, self.quotes());
            Some(Prefix::Quote(at.map_or(0, |at| column_of(src, at) + 2)))
        } else if matches!(
            kind(node),
            NodeKind::ListItem | NodeKind::DefinitionDescription | NodeKind::Footnote
        ) {
            let base = self.prefixes.iter().rev().find_map(|p| match *p {
                Prefix::Quote(base) => Some(base),
                Prefix::Marker(_) => None,
            });
            span(node).map(|(start, _)| {
                Prefix::Marker(column_of(src, start).saturating_sub(base.unwrap_or(0)))
            })
        } else {
            None
        };
        prefix.is_some_and(|p| {
            self.prefixes.push(p);
            true
        })
    }

    pub(super) fn leave(&mut self) {
        self.prefixes.pop();
    }

    /// The text of a later line of a paragraph: behind the prefixes of the containers that own
    /// it. The first container that does not own the line makes it a lazy line, and the
    /// containers inside that one strip nothing from it (C2-B-024, C2-B-026).
    pub(super) fn later_line_text<'s>(&self, line: &'s str) -> &'s str {
        line.get(self.owned_prefix(line)..)
            .unwrap_or("")
            .trim_start_matches([' ', '\t'])
    }

    /// The end of the prefixes of the containers that own `line`. An item counts its indent
    /// from the content of the innermost owning quote: its `>` and one blank after it.
    fn owned_prefix(&self, line: &str) -> usize {
        let (mut at, mut base) = (0, 0);
        for p in &self.prefixes {
            let t = line.get(at..).unwrap_or("").trim_start_matches([' ', '\t']);
            let first = line.len() - t.len();
            match *p {
                Prefix::Quote(_) => {
                    // A `>` before a non-blank is label text on a lazy line, not a quote marker.
                    if !t
                        .strip_prefix('>')
                        .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t']))
                    {
                        break;
                    }
                    at = first + 1;
                    base = column_of(line, at) + 1;
                }
                Prefix::Marker(col) => {
                    if t.is_empty() || column_of(line, first).saturating_sub(base) <= col {
                        break;
                    }
                }
            }
        }
        at
    }
}

/// C2-B-004: the column of byte `at` in its line, a tab advancing to the next multiple of 4.
fn column_of(src: &str, at: usize) -> usize {
    let head = src.get(..at).unwrap_or("");
    let line = head
        .get(head.rfind('\n').map_or(0, |i| i + 1)..)
        .unwrap_or("");
    line.bytes().fold(
        0,
        |col, b| if b == b'\t' { col / 4 * 4 + 4 } else { col + 1 },
    )
}
