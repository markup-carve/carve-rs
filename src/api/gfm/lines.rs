//! The lines of a GFM source that a link definition can stand on.

use super::{Definition, closing_bracket, mark_literal_lines, scan_definitions};
use comrak::nodes::{Node, NodeValue};
use std::collections::HashSet;

/// The lines of a source that hold no definition opener or continuation.
pub(super) struct LineSets {
    code: HashSet<usize>,
    /// Lines a paragraph's text continues on.
    text: HashSet<usize>,
    /// The text lines, code lines and note openers: a definition continues on none.
    literal: HashSet<usize>,
}

impl LineSets {
    pub(super) fn of(root: Node<'_>, lines: &[&str]) -> Self {
        let mut code = HashSet::new();
        let mut literal = HashSet::new();
        let mut notes = HashSet::new();
        for node in root.descendants() {
            let data = node.data.borrow();
            if matches!(
                data.value,
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) | NodeValue::Code(_)
            ) {
                code.extend(data.sourcepos.start.line..=data.sourcepos.end.line);
            }
            if matches!(data.value, NodeValue::FootnoteDefinition(_)) {
                notes.insert(data.sourcepos.start.line);
            }
            if let NodeValue::Text(text) = &data.value {
                mark_literal_lines(text, data.sourcepos, lines, &mut literal);
            }
        }
        let text = literal.clone();
        literal.extend(code.iter().chain(&notes));
        Self {
            code,
            text,
            literal,
        }
    }

    pub(super) fn scan(
        &self,
        lines: &[&str],
        gfm: bool,
    ) -> (
        Vec<Definition>,
        Vec<(usize, usize, String)>,
        HashSet<String>,
    ) {
        scan_definitions(lines, &self.code, &self.text, &self.literal, gfm)
    }
}

/// The byte range of the label of each GFM link definition of `source` whose
/// label closes on its opening line.
pub(in crate::api) fn definition_labels(root: Node<'_>, source: &str) -> Vec<(usize, usize)> {
    let lines: Vec<_> = source.lines().collect();
    let starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let (_, assessed, _) = LineSets::of(root, &lines).scan(&lines, true);
    assessed
        .into_iter()
        .filter_map(|(line, column, _)| {
            let open = starts.get(line.checked_sub(1)?)? + column.checked_sub(1)?;
            let rest = lines.get(line - 1)?.get(column - 1..)?;
            let close = closing_bracket(rest)?;
            Some((open + 1, open + close))
        })
        .collect()
}
