//! `CommonMark` §4.6: a line with only a complete tag (start condition 7) cannot
//! interrupt a paragraph. On a lazy line comrak lets it (carve#7503). An indented
//! line cannot interrupt a paragraph either, so indenting the tag keeps the
//! document's meaning and stops comrak from opening an HTML block there.

use comrak::nodes::{Node, NodeValue};
use std::collections::{BTreeSet, HashMap};

/// A guard. A line in the middle of a misread block is judged again once the
/// lines above it are right, so a document settles after a few rounds.
const ROUNDS: usize = 16;

/// Bounds the growth of a line; deeper containers keep comrak's reading.
const MAX_INDENT: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaf {
    None,
    Paragraph,
    Heading,
    Closed,
}

/// `input` with its lazy tag lines indented, or `None` when `root` has none.
pub(super) fn rewrite(
    root: Node<'_>,
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<String> {
    let hidden = options.extension.footnotes && input.contains("[^") && hides_note(root, input);
    if !hidden && tag_blocks(root).is_empty() {
        return None;
    }
    let lines: Vec<&str> = input.split('\n').collect();
    // An uncalled footnote definition has no node otherwise.
    let mut options = options.clone();
    options.parse.leave_footnote_definitions = true;
    let mut names = HashMap::new();
    let found = if hidden {
        let arena = comrak::Arena::new();
        let whole = comrak::parse_document(&arena, input, &options);
        lazy_tags(whole, &leaves(whole, lines.len()), &lines, &mut names)
    } else {
        lazy_tags(root, &leaves(root, lines.len()), &lines, &mut names)
    };
    if found.is_empty() {
        return None;
    }
    settle(found, &lines, &options, &mut names)
}

fn settle(
    mut found: Vec<usize>,
    lines: &[&str],
    options: &comrak::Options<'_>,
    names: &mut HashMap<String, bool>,
) -> Option<String> {
    let widths = prefix_widths(lines);
    let mut tries = vec![0u8; lines.len()];
    let mut marked = BTreeSet::new();
    for round in 0..ROUNDS {
        for &line in &found {
            if let Some(tried) = tries.get_mut(line) {
                *tried += 1;
                marked.insert(line);
            }
        }
        let text = indented(lines, &marked, &widths);
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(&arena, &text, options);
        let leaves = leaves(root, lines.len());
        found = lazy_tags(root, &leaves, lines, names);
        found.retain(|&line| round < ROUNDS / 2 && tries.get(line).is_some_and(|&n| n < 2));
        let before = marked.len();
        marked.retain(|&line| matches!(leaves.get(line), Some(Leaf::Paragraph | Leaf::Heading)));
        if found.is_empty() && marked.len() == before {
            return Some(text);
        }
    }
    None
}

/// Whether `root` lacks a footnote definition of an input that has a tag line
/// below the text of a note.
fn hides_note(root: Node<'_>, input: &str) -> bool {
    let definition = |line: &str| line.contains("[^") && line.contains("]:");
    let tag = |line: &str| {
        line.get(tag_start(line)..)
            .is_some_and(|text| text.starts_with('<') && text.trim_end().ends_with('>'))
    };
    // A note's paragraph starts behind its label or on a line indented as note text.
    let (mut blank, mut note) = (true, false);
    let below_note = input.lines().any(|line| {
        let below = note && tag(line);
        let indented = blank && line.starts_with(['\t', ' ']);
        blank = line.trim().is_empty();
        note = !blank && (note || indented || definition(line));
        below
    });
    if !below_note {
        return false;
    }
    let kept = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::FootnoteDefinition(_)));
    input.lines().filter(|line| definition(line)).count() > kept.count()
}

/// The first and last line of each HTML block of start condition 7 that may
/// stand on a lazy line: no container opens on its first line.
fn tag_blocks(root: Node<'_>) -> Vec<(usize, usize)> {
    root.descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            let NodeValue::HtmlBlock(html) = &data.value else {
                return None;
            };
            let start = data.sourcepos.start.line;
            let opened = node.parent().is_some_and(|parent| {
                !matches!(parent.data.borrow().value, NodeValue::Document)
                    && parent.data.borrow().sourcepos.start.line == start
            });
            (html.block_type == 7 && start > 1 && !opened)
                .then(|| (start - 1, data.sourcepos.end.line.max(start) - 1))
        })
        .collect()
}

/// The kind of leaf block on each line.
fn leaves(root: Node<'_>, count: usize) -> Vec<Leaf> {
    let mut leaves = vec![Leaf::None; count];
    for node in root.descendants() {
        let data = node.data.borrow();
        let leaf = match data.value {
            NodeValue::Paragraph => Leaf::Paragraph,
            NodeValue::Heading(_) => Leaf::Heading,
            NodeValue::CodeBlock(_)
            | NodeValue::HtmlBlock(_)
            | NodeValue::ThematicBreak(_)
            | NodeValue::TableRow(_)
            | NodeValue::FrontMatter(_) => Leaf::Closed,
            _ => continue,
        };
        let pos = data.sourcepos;
        for line in pos.start.line..=pos.end.line {
            if let Some(slot) = leaves.get_mut(line.wrapping_sub(1)) {
                *slot = leaf;
            }
        }
    }
    leaves
}

/// The tag lines of the blocks in `root` that start below an open paragraph. The lines
/// after the first one are marked with it, so a run of tags takes one round.
fn lazy_tags(
    root: Node<'_>,
    leaves: &[Leaf],
    lines: &[&str],
    names: &mut HashMap<String, bool>,
) -> Vec<usize> {
    let mut found = Vec::new();
    for (start, end) in tag_blocks(root) {
        if !below_paragraph(start, leaves, lines) {
            continue;
        }
        found.push(start);
        found.extend(
            (start + 1..=end)
                .filter(|&at| lines.get(at).is_some_and(|line| is_tag_line(line, names))),
        );
    }
    found
}

/// A paragraph of only link definitions leaves no node, so a line of no leaf
/// counts when it holds text.
fn below_paragraph(start: usize, leaves: &[Leaf], lines: &[&str]) -> bool {
    let Some(above) = start.checked_sub(1) else {
        return false;
    };
    match leaves.get(above) {
        Some(Leaf::Paragraph) => true,
        Some(Leaf::None) => lines.get(above).is_some_and(|line| {
            let marker = |c: char| " \t>*+-.)".contains(c) || c.is_ascii_digit();
            !line.trim_matches(marker).is_empty()
        }),
        _ => false,
    }
}

/// Whether `line` is one tag that can only open an HTML block by condition 7.
fn is_tag_line(line: &str, names: &mut HashMap<String, bool>) -> bool {
    let tag = line.get(tag_start(line)..).unwrap_or("").trim_end();
    if !tag.starts_with('<') || !tag.ends_with('>') {
        return false;
    }
    let end = tag
        .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '<' | '/' | '-'))
        .unwrap_or(tag.len());
    let name = tag.get(..end).unwrap_or("").trim_end_matches('/');
    if let Some(&known) = names.get(name) {
        return known;
    }
    let arena = comrak::Arena::new();
    let probe = comrak::parse_document(&arena, &format!("{name}>\n"), &comrak::Options::default());
    let only_tag = probe.first_child().is_some_and(
        |node| matches!(&node.data.borrow().value, NodeValue::HtmlBlock(html) if html.block_type == 7),
    );
    names.insert(name.to_owned(), only_tag);
    only_tag
}

/// The offset behind the quote markers a line has.
fn tag_start(line: &str) -> usize {
    line.find(|c| !matches!(c, ' ' | '\t' | '>'))
        .unwrap_or(line.len())
}

/// Per line, the widest container prefix since the last blank line. A line
/// indented four columns past it is indented in every container it can match.
fn prefix_widths(lines: &[&str]) -> Vec<usize> {
    let mut widest = 0;
    lines
        .iter()
        .map(|line| {
            widest = if line.trim().is_empty() {
                0
            } else {
                widest.max(prefix_width(line))
            };
            widest
        })
        .collect()
}

fn prefix_width(line: &str) -> usize {
    let mut width = 0;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        match c {
            '\t' => width += 4,
            ' ' | '>' | '*' | '+' | '-' | '.' | ')' | '0'..='9' => width += 1,
            '[' if rest.starts_with("[^") => {
                let Some((_, body)) = rest.split_once("]:") else {
                    break;
                };
                width += 4;
                rest = body;
                continue;
            }
            _ => break,
        }
        rest = rest.get(c.len_utf8()..).unwrap_or("");
    }
    width
}

fn indented(lines: &[&str], marked: &BTreeSet<usize>, widths: &[usize]) -> String {
    let mut out = String::new();
    for (at, line) in lines.iter().enumerate() {
        if at > 0 {
            out.push('\n');
        }
        if marked.contains(&at) {
            let (prefix, tag) = line.split_at(tag_start(line));
            let width = widths.get(at).map_or(0, |&w| w.min(MAX_INDENT)) + 4;
            out.push_str(prefix);
            out.extend(std::iter::repeat_n(' ', width));
            out.push_str(tag);
        } else {
            out.push_str(line);
        }
    }
    out
}
