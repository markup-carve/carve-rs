//! carve-js#5833 (carve#7166): a Djot footnote definition's attributes reach no
//! HTML and Carve has no slot for them, so the import reports each attribute
//! block at its Djot source line, as the 0.1 importer did with
//! `djot-footnote-definition-attributes-dropped`. Ported from carve-js
//! `import/src/djot-note-attributes.ts`.

use crate::api::{Assessment, ByteRange, Entry};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

const MESSAGE: &str =
    "Carve cannot represent attributes on a footnote definition; they were dropped.";
const BLOCK_MESSAGE: &str = "Block attributes have no following block in their container; dropped.";

/// The footnote definitions of a Djot input as its parse goes by.
#[derive(Debug, Default, Clone)]
pub(crate) struct Notes {
    /// Per definition, its span start and the offset of its `[^label]:` marker.
    definitions: Vec<(usize, usize)>,
    /// Per open definition, whether it carries an attribute that is not a comment.
    open: Vec<bool>,
    /// Per label, whether the winning definition carries one: as in djot.js,
    /// the one that closes last, so an outer definition wins over a nested one.
    winners: HashMap<String, bool>,
    /// carve#7402: the `{` offset of each block attribute group the parse dropped.
    pub(crate) dropped_groups: Vec<usize>,
}

impl Notes {
    pub(crate) fn inside_note(&self) -> bool {
        !self.open.is_empty()
    }

    /// Records a footnote definition event of the parse of `input`.
    pub(crate) fn see(
        &mut self,
        event: &crate::jotdown::Event<'_>,
        span: &std::ops::Range<usize>,
        input: &str,
    ) {
        use crate::jotdown::{Container, Event};
        let attrs = match event {
            Event::Start(Container::Footnote { .. }, attrs) => attrs,
            Event::End(Container::Footnote { label }) => {
                let attributed = self.open.pop().unwrap_or(false);
                self.winners.insert(label.to_string(), attributed);
                return;
            }
            _ => return,
        };
        self.open.push(attrs.unique_pairs().next().is_some());
        // The span opens at the attribute group the parser gave the
        // definition and ends after its `[^label]:` marker.
        let Some(marker) = input
            .get(span.clone())
            .and_then(|text| text.rfind("[^"))
            .map(|at| span.start + at)
        else {
            return;
        };
        self.definitions.push((span.start, marker));
    }

    /// One `import-attribute-dropped` entry per attribute block of a
    /// footnote definition, at the block's opening line.
    /// Then one per block attribute group the parse dropped (carve#7402),
    /// unless the footnote entry already reports it.
    pub(crate) fn losses(&self, input: &str) -> Vec<Entry> {
        let mut out = self.note_losses(input);
        let taken: Vec<usize> = out
            .iter()
            .filter_map(|e| e.range.as_ref().map(|r| r.start_offset))
            .collect();
        out.extend(block_entries(
            input,
            self.dropped_groups
                .iter()
                .copied()
                .filter(|offset| !taken.contains(offset)),
        ));
        out
    }

    fn note_losses(&self, input: &str) -> Vec<Entry> {
        if self.definitions.is_empty() || !self.may_lose(input) {
            return Vec::new();
        }
        let (lines, line_starts) = split_lines(input);
        let mut found = Vec::new();
        for &(start, marker) in &self.definitions {
            let attached = group_blocks(input, start, marker);
            if attached.is_empty() {
                found.extend(detached_starts(&lines, &line_starts, marker));
            } else {
                found.extend(attached);
            }
        }
        found
            .iter()
            .filter_map(|&offset| {
                let line = line_starts.partition_point(|&s| s <= offset);
                entry(&lines, &line_starts, line, offset)
            })
            .collect()
    }
}

impl Notes {
    /// An attached attribute stays on a winning definition; a blank line
    /// detaches one (carve-js `mayHaveNoteAttributeLoss`).
    fn may_lose(&self, input: &str) -> bool {
        input.contains('{')
            && input.contains("[^")
            && (self.winners.values().any(|&attributed| attributed)
                || DETACHED.as_ref().is_some_and(|re| re.is_match(input)))
    }
}

static DETACHED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\}[ \t]*(?:\r?\n)(?:[ \t>]*\r?\n)+[ \t>]*\[\^[^\]\r\n]+\]:").ok()
});

/// The non-comment attribute blocks of the group `start..end`.
fn group_blocks(input: &str, start: usize, end: usize) -> Vec<usize> {
    let bytes = input.as_bytes();
    let mut found = Vec::new();
    let mut at = start;
    while at < end {
        if bytes.get(at) != Some(&b'{') {
            at += 1;
            continue;
        }
        match block_end(bytes, at, end) {
            Ok(Some(close)) => {
                if !bytes.get(at..=close).is_some_and(comment_only) {
                    found.push(at);
                }
                at = close + 1;
            }
            _ => at += 1,
        }
    }
    found
}

/// Attribute lines a blank line separates from the definition: the parser
/// detaches them, and the 0.1 importer still reported them.
fn detached_starts(lines: &[&str], line_starts: &[usize], marker: usize) -> Vec<usize> {
    let definition_line = line_starts.partition_point(|&s| s <= marker);
    let mut blank = definition_line - 1;
    while blank > 0 && lines.get(blank - 1).is_some_and(|l| content(l).is_empty()) {
        blank -= 1;
    }
    if blank == definition_line - 1 {
        return Vec::new();
    }
    attribute_lines(lines, blank + 1, 0)
        .into_iter()
        .filter_map(|line| {
            let text = lines.get(line - 1)?;
            Some(line_starts.get(line - 1)? + text.find('{')?)
        })
        .collect()
}

fn split_lines(input: &str) -> (Vec<&str>, Vec<usize>) {
    let mut lines = Vec::new();
    let mut starts = Vec::new();
    let mut start = 0usize;
    let bytes = input.as_bytes();
    let mut at = 0usize;
    while at < bytes.len() {
        match bytes.get(at) {
            Some(b'\r') => {
                lines.push(input.get(start..at).unwrap_or(""));
                starts.push(start);
                at += if bytes.get(at + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = at;
            }
            Some(b'\n') => {
                lines.push(input.get(start..at).unwrap_or(""));
                starts.push(start);
                at += 1;
                start = at;
            }
            _ => at += 1,
        }
    }
    lines.push(input.get(start..).unwrap_or(""));
    starts.push(start);
    (lines, starts)
}

/// The text of a line once its block quote markers and spaces are gone.
fn content(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>']).trim_end()
}

struct Block {
    open: usize,
    close: usize,
    comment: bool,
}

/// The closing brace of the block opening at `open`: `Err(())` at a nested
/// brace, `Ok(None)` past `limit`.
fn block_end(text: &[u8], open: usize, limit: usize) -> Result<Option<usize>, ()> {
    let mut quoted = false;
    let mut comment = false;
    let mut at = open + 1;
    while let Some(&ch) = text.get(at).filter(|_| at < limit) {
        if quoted {
            if ch == b'\\' {
                at += 1;
            } else if ch == b'"' {
                quoted = false;
            }
        } else if comment {
            comment = ch != b'%' && ch != b'}';
        } else if ch == b'"' {
            quoted = true;
        } else if ch == b'%' {
            comment = true;
        } else if ch == b'{' {
            return Err(());
        }
        if ch == b'}' && !quoted {
            return Ok(Some(at));
        }
        at += 1;
    }
    Ok(None)
}

/// A block of Djot comments only sets no attribute; a comment may end at the brace.
fn comment_only(block: &[u8]) -> bool {
    let Some(inner) = block.strip_prefix(b"{").and_then(|b| b.strip_suffix(b"}")) else {
        return false;
    };
    let mut at = 0usize;
    while let Some(&ch) = inner.get(at) {
        if ch.is_ascii_whitespace() {
            at += 1;
        } else if ch == b'%' {
            match inner
                .get(at + 1..)
                .and_then(|rest| rest.iter().position(|&c| c == b'%'))
            {
                Some(end) => at += end + 2,
                None => return !inner.get(at + 1..).is_some_and(|rest| rest.contains(&b'}')),
            }
        } else {
            return false;
        }
    }
    true
}

/// The `{...}` blocks that open a line of `text`, in order.
fn line_blocks(text: &str) -> Vec<Block> {
    let bytes = text.as_bytes();
    let mut blocks = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes.get(at) != Some(&b'{') || (at > 0 && bytes.get(at - 1) != Some(&b'\n')) {
            at += 1;
            continue;
        }
        match block_end(bytes, at, bytes.len()) {
            // An unclosed block runs to the end, so no later block can close the run.
            Ok(None) => break,
            Err(()) => at += 1,
            Ok(Some(close)) => {
                let comment = bytes.get(at..=close).is_some_and(comment_only);
                blocks.push(Block {
                    open: at,
                    close,
                    comment,
                });
                at = close + 1;
            }
        }
    }
    blocks
}

/// The opening line of each attribute block right above the definition on
/// `definition_line`, top first, reading up to the last blank line and never
/// above `floor`.
fn attribute_lines(lines: &[&str], definition_line: usize, floor: usize) -> Vec<usize> {
    let mut top = definition_line;
    while top - 1 > floor
        && lines
            .get(top - 2)
            .is_some_and(|line| !content(line).is_empty())
    {
        top -= 1;
    }
    let run: Vec<&str> = lines
        .get(top - 1..definition_line - 1)
        .unwrap_or_default()
        .iter()
        .map(|line| content(line))
        .collect();
    let text = run.join("\n");
    let mut starts = vec![0usize];
    for line in &run {
        starts.push(starts.last().copied().unwrap_or(0) + line.len() + 1);
    }
    let mut found = Vec::new();
    let mut end = text.len().checked_sub(1);
    let mut line = run.len().saturating_sub(1);
    for block in line_blocks(&text).iter().rev() {
        if Some(block.close) != end {
            break;
        }
        while line > 0 && starts.get(line).is_some_and(|&s| s > block.open) {
            line -= 1;
        }
        if !block.comment {
            found.insert(0, top + line);
        }
        end = block.open.checked_sub(2);
    }
    found
}

/// From the `{` to the end of its line, as carve-js `djotBlockAttributeLosses`;
/// `offsets` ascend, so the line count runs once over the input.
fn block_entries(input: &str, offsets: impl Iterator<Item = usize>) -> Vec<Entry> {
    let mut line = 1;
    let mut counted = 0;
    offsets
        .map(|offset| {
            line += input
                .get(counted..offset)
                .map_or(0, |gap| gap.matches('\n').count());
            counted = counted.max(offset);
            let rest = input.get(offset..).unwrap_or("");
            let line_end = rest.find('\n').unwrap_or(rest.len());
            let text = rest.get(..line_end).unwrap_or("");
            let end = offset + text.strip_suffix('\r').unwrap_or(text).len();
            block_entry(offset, end, line)
        })
        .collect()
}

fn block_entry(offset: usize, end: usize, source_line: usize) -> Entry {
    Entry {
        code: "import-attribute-dropped".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: BLOCK_MESSAGE.into(),
        path: None,
        range: Some(ByteRange {
            start_offset: offset,
            end_offset: end,
        }),
        file: None,
        foreign_type: Some("block_attributes".into()),
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
        assessment: Some(Assessment {
            source_line,
            fidelity: "dropped".into(),
            confidence: "exact".into(),
        }),
    }
}

fn entry(
    lines: &[&str],
    line_starts: &[usize],
    source_line: usize,
    offset: usize,
) -> Option<Entry> {
    let text = lines.get(source_line.checked_sub(1)?)?;
    let start = line_starts.get(source_line - 1)?;
    Some(Entry {
        code: "import-attribute-dropped".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: MESSAGE.into(),
        path: None,
        range: Some(ByteRange {
            start_offset: offset,
            end_offset: start + text.len(),
        }),
        file: None,
        foreign_type: Some("footnote".into()),
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
        assessment: Some(Assessment {
            source_line,
            fidelity: "dropped".into(),
            confidence: "exact".into(),
        }),
    })
}
