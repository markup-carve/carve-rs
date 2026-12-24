//! Inline HTML tag pairs a GFM import reads as markup, and the pairs an
//! authored abbreviation definition line keeps raw (carve-js `pairedSemanticTags`).

use super::markdown::wants_source_lines;
use super::markdown_tasks::paired_abbreviation_tags;
use std::collections::HashSet;

/// The inline tags the import reads as markup; it keeps every other tag raw.
pub(in crate::api) fn markup_tags(
    root: comrak::nodes::Node<'_>,
    input: &str,
    gfm: bool,
) -> HashSet<usize> {
    if !gfm || !input.contains('<') {
        return HashSet::new();
    }
    let nodes: Vec<_> = root.descendants().collect();
    let lines: Vec<_> = if wants_source_lines(input, gfm) {
        input.lines().collect()
    } else {
        Vec::new()
    };
    markup(&nodes, input, &lines, gfm)
}

/// [`markup_tags`] of nodes already listed in document order.
pub(super) fn markup(
    nodes: &[comrak::nodes::Node<'_>],
    input: &str,
    lines: &[&str],
    gfm: bool,
) -> HashSet<usize> {
    if !gfm || !input.contains('<') {
        return HashSet::new();
    }
    let mut tags = paired(nodes, lines);
    tags.extend(paired_abbreviation_tags(nodes, gfm));
    tags
}

/// Only paired known HTML tags can enter the native HTML mapping. An unmatched
/// tag remains literal source rather than changing the structure of later text.
fn paired(nodes: &[comrak::nodes::Node<'_>], lines: &[&str]) -> HashSet<usize> {
    use comrak::nodes::NodeValue;
    let mut pairs = HashSet::new();
    let mut open: Vec<(String, comrak::nodes::Node<'_>)> = Vec::new();
    let mut run = DefinitionRun::default();
    for &node in nodes {
        let data = node.data.borrow();
        match &data.value {
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell => {
                open.clear();
                run.flush(&mut pairs, lines);
                run.start = matches!(data.value, NodeValue::Paragraph)
                    .then_some((data.sourcepos.start.line, data.sourcepos.start.column));
                continue;
            }
            NodeValue::Strong(_) => {
                run.strong_lines.insert(data.sourcepos.start.line);
                continue;
            }
            _ => {}
        }
        let NodeValue::HtmlInline(value) = &data.value else {
            continue;
        };
        let Some((closing, name)) = semantic_tag(value) else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        if !closing {
            open.push((name, node));
        } else if open.last().is_some_and(|(last, _)| *last == name) {
            if let Some((_, start)) = open.pop() {
                run.tags.push((start, node));
            }
        } else {
            open.clear();
        }
    }
    run.flush(&mut pairs, lines);
    pairs
}

/// The tag pairs of one inline run. A pair with a tag on an authored
/// abbreviation definition line stays raw (carve-js `keepDefinitionTagsRaw`).
#[derive(Default)]
struct DefinitionRun<'a> {
    start: Option<(usize, usize)>,
    tags: Vec<(comrak::nodes::Node<'a>, comrak::nodes::Node<'a>)>,
    strong_lines: HashSet<usize>,
}

impl DefinitionRun<'_> {
    fn flush(&mut self, pairs: &mut HashSet<usize>, lines: &[&str]) {
        for (open, close) in std::mem::take(&mut self.tags) {
            if !self.authored(open, lines) && !self.authored(close, lines) {
                pairs.insert(super::node_id(open));
                pairs.insert(super::node_id(close));
            }
        }
        self.strong_lines.clear();
    }

    /// A line holding an authored strong run is no definition in 0.1.
    fn authored(&self, node: comrak::nodes::Node<'_>, lines: &[&str]) -> bool {
        let pos = node.data.borrow().sourcepos.start;
        if self.strong_lines.contains(&pos.line) {
            return false;
        }
        let Some(line) = lines.get(pos.line.saturating_sub(1)) else {
            return false;
        };
        let from = match self.start {
            Some((start_line, column)) if start_line == pos.line => column.saturating_sub(1),
            _ => 0,
        };
        line.get(from..pos.column.saturating_sub(1))
            .is_some_and(definition_line_lead)
    }
}

/// `^(?:[ \t]*>[ \t]?)*[ \t]*\*\[[^\]\r\n]+\]:`
fn definition_line_lead(text: &str) -> bool {
    let mut rest = text.trim_start_matches([' ', '\t']);
    while let Some(after) = rest.strip_prefix('>') {
        rest = after
            .strip_prefix([' ', '\t'])
            .unwrap_or(after)
            .trim_start_matches([' ', '\t']);
    }
    rest.strip_prefix("*[")
        .and_then(|rest| rest.find(']').map(|at| (rest, at)))
        .is_some_and(|(rest, at)| {
            at > 0 && !rest[..at].contains(['\r', '\n']) && rest[at + 1..].starts_with(':')
        })
}

fn semantic_tag(value: &str) -> Option<(bool, &str)> {
    let inner = value.strip_prefix('<')?.strip_suffix('>')?.trim();
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let name = rest.split_ascii_whitespace().next()?;
    let known = [
        "b", "del", "em", "i", "ins", "mark", "s", "strike", "strong", "sub", "sup", "u",
    ];
    known
        .contains(&name.to_ascii_lowercase().as_str())
        .then_some((closing, name))
}
