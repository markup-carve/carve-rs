//! C2-W-117: a raw block whose format opens no raw fence is written as text. Nothing in it may open a fence, a code span
//! or a comment: that would take in the text or the blocks behind it.

use super::grammar::{self, byte};
use super::node::{children, for_each_slot, id, kind, s, text};
use super::state::{Writer, lose};
use crate::ast::NodeKind;
use crate::syntax::is_fence_word;
use crate::view::V;
use std::collections::HashSet;

/// Whether `node` is a raw block that no fence spells. One with a readable first word stays a raw block (C2-B-118).
pub(super) fn is_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::RawBlock && !opens_raw(s(node, "format").unwrap_or_default())
}

/// Whether the marker of a raw inline spells the format of `node`.
pub(super) fn spells_format(node: V<'_>) -> bool {
    is_fence_word(s(node, "format").unwrap_or_default(), true)
}

/// C2-W-117: loses each raw inline below `root` that reads back as a code span and a text, because no marker spells its
/// format. A loss beside it can end the comparison in front of it. `is_written` tells whether the source holds a slot.
pub(super) fn lose_unread_inlines<'t>(
    w: &mut Writer<'_>,
    root: V<'t>,
    is_written: &dyn Fn(V<'t>, &str) -> bool,
) {
    let lost = super::lost::lost_nodes(w);
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        // C2-W-124: below a lost node only that one is reported.
        if lost.contains(&id(node)) {
            continue;
        }
        if kind(node) == NodeKind::RawInline && !spells_format(node) && !w.is_lost(node) {
            lose(w, node, None);
        }
        for_each_slot(node, false, &mut |nodes, slot, _| {
            if !slot.starts_with("fallback") && is_written(node, slot) {
                pending.extend(nodes.iter());
            }
        });
    }
}

/// Whether `line` is blank. It can keep the CR of a CRLF line end.
fn is_blank_line(line: &str) -> bool {
    crate::chars::is_blank_line(line.strip_suffix('\r').unwrap_or(line))
}

fn opens_raw(format: &str) -> bool {
    let first = format.split('\n').next().unwrap_or_default();
    first.starts_with(|c: char| c.is_ascii_alphabetic()) && !first.contains('`')
}

/// How many paragraphs `node` reads back as behind the first one: blank lines split a raw block written as text.
pub(super) fn further_paragraphs(node: V<'_>) -> usize {
    if !is_text(node) {
        return 0;
    }
    let format = s(node, "format").unwrap_or_default();
    let value = text(node);
    let last = value.strip_suffix('\n').unwrap_or(value);
    let lines = last.split('\n').filter(|_| !value.is_empty());
    let mut was_blank = false;
    let starts_blank = |line: &&str| {
        let is_blank = is_blank_line(line);
        std::mem::replace(&mut was_blank, is_blank) != is_blank && is_blank
    };
    let lines = format.split('\n').skip(1).chain(lines);
    lines.filter(starts_blank).count()
}

/// `source` with a backslash at each opener. `is_in_item` tells whether it stands in a list item, where a marker can end
/// a paragraph. `link_keys` are the keys of the link definitions.
pub(super) fn spelled(source: &str, is_in_item: bool, link_keys: &HashSet<String>) -> String {
    let lines = text_lines(source, is_in_item).join("\n");
    super::live_text::all_text(lines, link_keys)
}

fn text_lines(source: &str, is_in_item: bool) -> Vec<String> {
    let lengths = RunLengths::of(source);
    // The fence in front takes a backslash of its own.
    let mut place = Place::Paragraph;
    let mut lines = Vec::new();
    for (at, line) in source.split('\n').enumerate() {
        let mut line = lengths.escaped(line);
        if at > 0 {
            place.escape_block_opener(&mut line);
        }
        place = if is_blank_line(&line) {
            Place::Start
        } else if is_in_item {
            Place::ItemParagraph
        } else {
            Place::Paragraph
        };
        lines.push(line);
    }
    lines
}

/// The lengths of the backtick runs in a source.
struct RunLengths(HashSet<usize>);

impl RunLengths {
    fn of(source: &str) -> Self {
        let runs = source
            .as_bytes()
            .split(|b| *b != byte::TICK)
            .map(<[u8]>::len);
        let mut lengths: HashSet<usize> = runs.filter(|length| *length > 0).collect();
        // A run that is escaped throughout reads as runs of one.
        if lengths.iter().any(|length| lengths.contains(&(length + 1))) {
            lengths.insert(1);
        }
        Self(lengths)
    }

    /// `line` with a backslash at each run of backticks, each comment and a div fence.
    fn escaped(&self, line: &str) -> String {
        let bytes = line.as_bytes();
        let lead = bytes.iter().take_while(|b| is_blank(**b)).count();
        let mut out = String::with_capacity(line.len() + 1);
        let (mut from, mut at, mut is_escaped) = (0, 0, false);
        while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
            let before = bytes.get(..at).unwrap_or_default();
            let is_behind_blank =
                before.last().is_none_or(|b| is_blank(*b)) || before.ends_with(NO_BREAK_SPACE);
            let run = rest.iter().take_while(|b| **b == byte::TICK).count();
            let opens = run > 0
                || rest.starts_with(b"{%")
                || (is_behind_blank && rest.starts_with(b"%%"))
                || (at == lead && rest.starts_with(grammar::DIV_FENCE.prefix.as_bytes()));
            if opens {
                out.push_str(line.get(from..at).unwrap_or_default());
                from = at;
                if !is_escaped {
                    out.push('\\');
                }
            }
            // The backslash at the first backtick leaves the others as a run, which opens a code span where the text
            // holds another run of their length.
            if run > 1 && self.0.contains(&(run - 1)) {
                out.push_str(&"`\\".repeat(run - 1));
                from = at + run - 1;
            }
            is_escaped = rest.first() == Some(&byte::ESCAPE) && !is_escaped;
            at += run.max(1);
        }
        out.push_str(line.get(from..).unwrap_or_default());
        out
    }
}

const NO_BREAK_SPACE: &[u8] = "\u{a0}".as_bytes();

fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t')
}

fn only_child(node: V<'_>) -> Option<V<'_>> {
    children(node).first().filter(|_| children(node).len() == 1)
}

/// Where a line stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Behind a blank line.
    Start,
    /// Below a line of a paragraph.
    Paragraph,
    /// The same in a list item.
    ItemParagraph,
}

impl Place {
    /// C2-W-092: a backslash in `line` where it opens another block than a paragraph.
    fn escape_block_opener(self, line: &mut String) {
        let text = line.trim_start_matches([' ', '\t']);
        // `<` opens no block, and it starts most lines of raw HTML.
        let is_marker = |c: char| c.is_ascii_punctuation() && !matches!(c, '\\' | '<');
        if text.is_empty()
            || (!text.starts_with(is_marker) && grammar::ordered_offset(text).is_none())
            || self.is_paragraph(text)
        {
            return;
        }
        // An ordered marker takes the backslash at its delimiter.
        let lead = line.len() - text.len();
        if let Some(at) = text.find(|c: char| c.is_ascii_punctuation()) {
            line.insert(lead + at, '\\');
        }
    }

    /// Whether `text` reads as a line of a paragraph here.
    fn is_paragraph(self, text: &str) -> bool {
        // An item and its list stand above the paragraph.
        let (before, above) = match self {
            Self::Start => ("", 0),
            Self::Paragraph => ("x\n", 0),
            Self::ItemParagraph => ("- x\n  ", 2),
        };
        let source = format!("{before}{text}");
        let arena = crate::Arena::for_input(&source);
        let options = crate::RenderOptions::default();
        let Ok((doc, _, _)) = crate::prepare(&source, &options, &arena, &mut Vec::new()) else {
            return false;
        };
        let mut block = only_child(V::Doc(arena.alloc(doc)));
        for _ in 0..above {
            block = block.and_then(only_child);
        }
        block.is_some_and(|block| kind(block) == NodeKind::Paragraph)
    }
}
