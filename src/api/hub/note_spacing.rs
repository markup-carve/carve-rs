//! A list whose item holds a footnote definition, spaced by the `CommonMark` list rules
//! as carve-js and 0.1 read it (carve-rs#5375). Comrak attributes a blank line after a
//! note's own blocks to the note, and an empty note to a blank line, so it can read
//! such a list the other way round.

use comrak::nodes::{Node, NodeValue};

/// The lines a block covers, 1-based and inclusive.
#[derive(Clone, Copy)]
struct Lines {
    start: usize,
    end: usize,
}

impl Lines {
    fn of(node: Node<'_>) -> Self {
        let pos = node.data.borrow().sourcepos;
        Self {
            start: pos.start.line,
            end: pos.end.line.max(pos.start.line),
        }
    }

    const fn holds(self, other: Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }
}

/// A direct block of a list item.
#[derive(Clone, Copy)]
struct Block {
    lines: Lines,
    /// A note, and whether it holds no block.
    note: Option<bool>,
    paragraph: bool,
}

/// The footnote definitions of the document, where its input holds one.
pub(super) fn notes<'a>(root: Node<'a>, input: &str) -> Vec<Node<'a>> {
    if !input.contains("[^") {
        return Vec::new();
    }
    root.descendants()
        .filter(|n| matches!(n.data.borrow().value, NodeValue::FootnoteDefinition(_)))
        .collect()
}

/// Sets the spacing of `list`, read by comrak as `tight`, and returns it.
pub(super) fn settle(list: Node<'_>, tight: bool, notes: &[Node<'_>], lines: &[&str]) -> bool {
    let Some(spaced) = self::tight(list, tight, notes, lines) else {
        return tight;
    };
    if let NodeValue::List(live) = &mut list.data.borrow_mut().value {
        live.tight = spaced;
    }
    spaced
}

/// The spacing of `list` where it differs from comrak's `tight`, as micromark and the
/// carve-js note boundaries read it:
/// - a blank line between a note and a later paragraph of its item makes the list loose,
///   also where the blank line ends a list or quote inside the note;
/// - an empty note is no blank line, so a list without one stays tight.
fn tight(list: Node<'_>, tight: bool, notes: &[Node<'_>], lines: &[&str]) -> Option<bool> {
    if notes.is_empty() {
        return None;
    }
    let blank = |line: usize| {
        lines
            .get(line.wrapping_sub(1))
            .is_some_and(|l| l.chars().all(|c| matches!(c, ' ' | '\t' | '>' | '\r')))
    };
    let items: Vec<Vec<Block>> = list
        .children()
        .map(|item| item_blocks(item, notes, &blank))
        .collect();
    let next_starts = list.children().skip(1).map(|n| Some(Lines::of(n).start));
    // Each note, the lines between it and the next block or item, and whether the next block
    // of its item that is no note is a paragraph.
    let gaps: Vec<(std::ops::Range<usize>, bool)> = items
        .iter()
        .zip(next_starts.chain([None]))
        .flat_map(|(blocks, next_item)| {
            blocks.iter().enumerate().filter_map(move |(at, block)| {
                block.note?;
                let after = blocks.get(at + 1);
                let next = after.map(|b| b.lines.start).or(next_item)?;
                // carve-js keeps a note's blank line across the notes after it, up to a paragraph.
                let paragraph = blocks
                    .get(at + 1..)
                    .and_then(|rest| rest.iter().find(|b| b.note.is_none()))
                    .is_some_and(|b| b.paragraph);
                Some((block.lines.end + 1..next, paragraph))
            })
        })
        .collect();
    let empty = |line: usize| {
        lines
            .get(line.wrapping_sub(1))
            .is_some_and(|l| l.trim().is_empty())
    };
    if tight {
        // A quoted blank line stays in the note unless a paragraph of the item follows.
        let parted = gaps.iter().any(|(between, paragraph)| {
            between.clone().any(empty) || (*paragraph && between.clone().any(&blank))
        });
        return parted.then_some(false);
    }
    // Comrak reads an empty note, and a quoted blank line after a note, as a blank line.
    let empty_note = items.iter().flatten().any(|b| b.note == Some(true));
    let in_note = |line: usize| {
        items
            .iter()
            .flatten()
            .any(|b| b.note.is_some() && b.lines.start <= line && line <= b.lines.end)
            || gaps
                .iter()
                .any(|(between, paragraph)| !paragraph && !empty(line) && between.contains(&line))
    };
    let all = Lines::of(list);
    let unparted = (all.start..=all.end).all(|l| !blank(l) || in_note(l));
    (unparted && (empty_note || gaps.iter().any(|(b, _)| !b.is_empty()))).then_some(true)
}

/// The direct blocks of `item` in source order, its notes among them. A note ends at its
/// last written line.
fn item_blocks(item: Node<'_>, notes: &[Node<'_>], blank: &dyn Fn(usize) -> bool) -> Vec<Block> {
    let mut blocks: Vec<Block> = item
        .children()
        .map(|n| Block {
            lines: Lines::of(n),
            note: None,
            paragraph: matches!(n.data.borrow().value, NodeValue::Paragraph),
        })
        .collect();
    let within = Lines::of(item);
    let own: Vec<Block> = notes
        .iter()
        .filter(|&&n| {
            let lines = Lines::of(n);
            within.holds(lines) && !blocks.iter().any(|b| b.lines.holds(lines))
        })
        .map(|&n| {
            let lines = Lines::of(n);
            Block {
                lines: Lines {
                    start: lines.start,
                    end: (lines.start..=lines.end)
                        .rev()
                        .find(|&l| !blank(l))
                        .unwrap_or(lines.start),
                },
                note: Some(n.first_child().is_none()),
                paragraph: false,
            }
        })
        .collect();
    blocks.extend(own);
    blocks.sort_unstable_by_key(|b| b.lines.start);
    blocks
}
