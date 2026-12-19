//! The container prefixes a later line of a paragraph carries, as the facts walk descends.

use super::opener_at;
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::ch;
use crate::write::node::{kind, span};

/// A container that a later line of a paragraph must carry to stand inside it. Its columns are
/// read only for a label that runs over lines.
#[derive(Clone, Copy)]
enum Prefix<'t> {
    /// A quote whose lines carry its mark.
    Quote(V<'t>),
    /// C2-B-025: an item, description or footnote body owns a line indented past its marker
    /// column, counted from the content column of the quote around it.
    Marker(V<'t>),
}

/// The containers around the node the walk stands on, outermost first.
#[derive(Default)]
pub(super) struct Chain<'t> {
    prefixes: Vec<Prefix<'t>>,
    quotes: usize,
}

impl<'t> Chain<'t> {
    /// The `>` quotes around the node.
    pub(super) fn quotes(&self) -> usize {
        self.quotes
    }

    /// Enters `node`; `quote` where it is a quote whose lines carry its mark. Returns whether
    /// `node` is a container, to [`Chain::leave`] after its children.
    pub(super) fn enter(&mut self, node: V<'t>, quote: bool) -> bool {
        let prefix = if quote {
            self.quotes += 1;
            Prefix::Quote(node)
        } else if matches!(
            kind(node),
            NodeKind::ListItem | NodeKind::DefinitionDescription | NodeKind::Footnote
        ) {
            Prefix::Marker(node)
        } else {
            return false;
        };
        self.prefixes.push(prefix);
        true
    }

    pub(super) fn leave(&mut self) {
        if let Some(Prefix::Quote(_)) = self.prefixes.pop() {
            self.quotes -= 1;
        }
    }

    /// The columns of the chain in `src`.
    pub(super) fn columns(&self, src: &str) -> Columns {
        let (mut quotes, mut base) = (0, 0);
        let columns = self
            .prefixes
            .iter()
            .map(|p| match *p {
                Prefix::Quote(node) => {
                    // Its content starts behind its `>` and one blank, on its opener line.
                    base = opener_at(node, src, quotes).map_or(0, |at| column_of(src, at) + 2);
                    quotes += 1;
                    Column::Quote
                }
                Prefix::Marker(node) => Column::Marker(
                    span(node).map_or(0, |(start, _)| column_of(src, start).saturating_sub(base)),
                ),
            })
            .collect();
        Columns(columns)
    }
}

/// A container of the chain with its marker column read from the source.
#[derive(Clone, Copy)]
enum Column {
    Quote,
    Marker(usize),
}

/// The containers of a chain with their columns, outermost first.
pub(super) struct Columns(Vec<Column>);

impl Columns {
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
        for c in &self.0 {
            let t = line.get(at..).unwrap_or("").trim_start_matches([' ', '\t']);
            let first = line.len() - t.len();
            match *c {
                Column::Quote => {
                    // A `>` before a non-blank is label text on a lazy line, not a quote marker.
                    if !t
                        .strip_prefix(ch::QUOTE)
                        .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t']))
                    {
                        break;
                    }
                    at = first + 1;
                    base = column_of(line, at) + 1;
                }
                Column::Marker(col) => {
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
