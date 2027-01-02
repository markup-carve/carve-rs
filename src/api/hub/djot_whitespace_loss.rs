//! Report Djot soft-break runs that native Carve source cannot spell (carve#7228).
//! Port of carve-js `import/src/djot-whitespace-loss.ts` at 16147177.

use crate::api::Entry;
use crate::jotdown::{Attributes, Container, Event, Parser};
use std::ops::Range;

type PendingLoss = (usize, usize, Entry);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ChildMode {
    #[default]
    Other,
    Paragraph,
    BlockEdges,
    Literal,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TerminalBlank {
    #[default]
    No,
    Yes,
}

pub(super) fn may_lose(input: &str) -> bool {
    input.contains('{')
        || input
            .as_bytes()
            .windows(2)
            .any(|pair| matches!(pair, [b' ' | b'\t', b'\r' | b'\n']))
}

#[derive(Default)]
struct Children {
    order: usize,
    mode: ChildMode,
    depth: usize,
    count: usize,
    loss_count: usize,
    preceding_space: bool,
    run: usize,
    run_start: usize,
    run_space: bool,
    run_cr_terminal: bool,
    terminal_blank: TerminalBlank,
}

impl Children {
    fn soft_break(&mut self) {
        if self.run == 0 {
            self.run_start = self.count;
            self.run_space = self.preceding_space;
        }
        self.run += 1;
        self.count += 1;
        self.preceding_space = false;
        self.run_cr_terminal = false;
    }

    fn text_with_cr(
        &mut self,
        text: &str,
        next_is_soft_break: bool,
        losses: &mut Vec<PendingLoss>,
    ) {
        let mut rest = text;
        while let Some(at) = rest.find('\r') {
            let before = &rest[..at];
            if !before.is_empty() {
                self.next(before.ends_with(' ') || before.ends_with('\t'), losses);
            }
            rest = &rest[at + 1..];
            rest = rest.strip_prefix('\n').unwrap_or(rest);
            if !rest.is_empty() || !next_is_soft_break {
                self.soft_break();
                self.run_cr_terminal = rest.is_empty();
            }
        }
        if !rest.is_empty() {
            self.next(rest.ends_with(' ') || rest.ends_with('\t'), losses);
        }
    }

    fn next(&mut self, text_space: bool, losses: &mut Vec<PendingLoss>) {
        self.finish(false, losses);
        self.count += 1;
        self.preceding_space = text_space;
    }

    fn finish(&mut self, at_end: bool, losses: &mut Vec<PendingLoss>) {
        if self.run == 0 {
            return;
        }
        if self.discard_terminal_cr(at_end) {
            self.run = 0;
            return;
        }
        let message = if self.run_space {
            Some("Djot plain space before a soft break removed")
        } else if matches!(self.mode, ChildMode::Paragraph | ChildMode::BlockEdges)
            && self.run_start == 0
        {
            Some("Djot leading soft break removed")
        } else if self.run > 1 {
            Some("Djot extra soft break removed")
        } else if matches!(self.mode, ChildMode::Paragraph | ChildMode::BlockEdges)
            && at_end
            && self.run == 1
        {
            Some("Djot trailing soft break removed")
        } else {
            None
        };
        if let Some(message) = message {
            self.loss_count += 1;
            losses.push((self.order, self.run_start, loss_entry(message)));
        }
        self.run = 0;
        self.run_space = false;
        self.run_cr_terminal = false;
    }

    fn discard_terminal_cr(&self, at_end: bool) -> bool {
        at_end
            && self.run == 1
            && self.run_cr_terminal
            && self.terminal_blank == TerminalBlank::No
            && (self.loss_count == 0 || self.mode != ChildMode::Paragraph || self.depth > 1)
    }
}

fn loss_entry(message: &str) -> Entry {
    Entry {
        code: "import-whitespace-normalized".into(),
        severity: "hint".into(),
        channel: "render-loss".into(),
        message: message.into(),
        path: None,
        range: None,
        file: None,
        foreign_type: Some("djot".into()),
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
        assessment: None,
    }
}

/// Jotdown drops eventless attribute-only paragraphs containing a bare CR.
pub(super) fn elided_attribute_breaks(input: &str) -> Vec<(usize, Entry)> {
    let normalized_crlf = input.replace("\r\n", "\n");
    let literals = literal_ranges(&normalized_crlf);
    let mut literal_cursor = 0usize;
    let mut losses = Vec::new();
    let mut lines = 0usize;
    let mut all_attributes = true;
    let mut previous_cr = false;
    let mut bare_between = false;
    let mut preceding_losses = 0usize;
    let mut at = 0usize;
    let mut block_start = 0usize;
    for piece in normalized_crlf.split_inclusive(['\r', '\n']) {
        let line_start = at;
        at += piece.len();
        let line = piece.trim_end_matches(['\r', '\n']).trim();
        if line.is_empty() {
            push_elided(
                &mut losses,
                &mut preceding_losses,
                &normalized_crlf[block_start..line_start],
                lines,
                all_attributes,
                bare_between,
                piece.ends_with('\r'),
            );
            lines = 0;
            all_attributes = true;
            previous_cr = false;
            bare_between = false;
            block_start = at;
            continue;
        }
        let in_literal = is_literal_line(&literals, &mut literal_cursor, line_start);
        let attribute = !in_literal && line.starts_with('{') && Attributes::try_from(line).is_ok();
        bare_between |= lines > 0 && previous_cr && attribute;
        all_attributes &= attribute;
        lines += 1;
        previous_cr = piece.ends_with('\r');
    }
    push_elided(
        &mut losses,
        &mut preceding_losses,
        &normalized_crlf[block_start..],
        lines,
        all_attributes,
        bare_between,
        false,
    );
    losses
}

fn is_literal_line(ranges: &[Range<usize>], cursor: &mut usize, offset: usize) -> bool {
    while ranges.get(*cursor).is_some_and(|range| range.end <= offset) {
        *cursor += 1;
    }
    ranges
        .get(*cursor)
        .is_some_and(|range| range.start <= offset && offset < range.end)
}

fn push_elided(
    losses: &mut Vec<(usize, Entry)>,
    preceding_losses: &mut usize,
    block: &str,
    lines: usize,
    all_attributes: bool,
    bare_between: bool,
    terminal_blank: bool,
) {
    if block.is_empty() {
        return;
    }
    let events: Vec<_> = Parser::new(block).collect();
    let reported = report(&events, &[], block.contains('\r'), terminal_blank);
    if lines >= 2
        && all_attributes
        && bare_between
        && !reported
            .iter()
            .any(|entry| entry.message == "Djot leading soft break removed")
    {
        losses.push((
            *preceding_losses,
            loss_entry("Djot leading soft break removed"),
        ));
    }
    *preceding_losses += reported.len();
}

fn literal_ranges(input: &str) -> Vec<Range<usize>> {
    let mut start = None;
    let mut ranges = Vec::new();
    for (event, range) in Parser::new(input).into_offset_iter() {
        match event {
            Event::Start(Container::CodeBlock { .. } | Container::RawBlock { .. }, _) => {
                start = Some(range.start);
            }
            Event::End(Container::CodeBlock { .. } | Container::RawBlock { .. }) => {
                if let Some(first) = start.take() {
                    ranges.push(first..range.end);
                }
            }
            _ => {}
        }
    }
    ranges
}

pub(super) fn trailing_attribute_line(input: &str) -> bool {
    let line = input
        .trim_end_matches(['\r', '\n'])
        .rsplit(['\r', '\n'])
        .next()
        .unwrap_or_default()
        .trim();
    line.starts_with('{') && Attributes::try_from(line).is_ok()
}

pub(super) fn single_content_before_trailing_attributes(input: &str) -> bool {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized.lines().collect();
    let Some(last) = lines.iter().rposition(|line| !line.trim().is_empty()) else {
        return false;
    };
    let Some(prior) = lines.get(..=last) else {
        return false;
    };
    let first = prior
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |at| at + 1);
    let mut content = 0;
    let mut attributes = false;
    let Some(block) = lines.get(first..=last) else {
        return false;
    };
    for line in block {
        let line = line.trim();
        if line.starts_with('{') && Attributes::try_from(line).is_ok() {
            attributes = true;
        } else {
            if attributes {
                return false;
            }
            content += 1;
        }
    }
    content == 1 && attributes
}

pub(super) fn terminal_wrapped_loss(input: &str) -> Entry {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let content = normalized
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .find(|line| !line.trim().starts_with('{'));
    let preceding_space = content.is_some_and(|line| line.ends_with(' ') || line.ends_with('\t'));
    loss_entry(if preceding_space {
        "Djot plain space before a soft break removed"
    } else {
        "Djot trailing soft break removed"
    })
}

fn mode(container: &Container<'_>) -> ChildMode {
    match container {
        Container::Paragraph => ChildMode::Paragraph,
        Container::Heading { .. } | Container::Caption => ChildMode::BlockEdges,
        Container::Verbatim
        | Container::RawInline { .. }
        | Container::RawBlock { .. }
        | Container::CodeBlock { .. }
        | Container::Math { .. } => ChildMode::Literal,
        _ => ChildMode::Other,
    }
}

fn record_text(
    children: &mut Children,
    text: &str,
    raw_image_text: bool,
    cr_input: bool,
    next_is_soft_break: bool,
    losses: &mut Vec<PendingLoss>,
) {
    if cr_input && !raw_image_text && children.mode != ChildMode::Literal {
        children.text_with_cr(text, next_is_soft_break, losses);
    } else {
        children.next(
            !raw_image_text && (text.ends_with(' ') || text.ends_with('\t')),
            losses,
        );
    }
}

/// Inspect each immediate child list in one pass over the Djot event tree.
pub(super) fn report(
    events: &[Event<'_>],
    raw_image_text_indices: &[usize],
    cr_input: bool,
    terminal_blank: bool,
) -> Vec<Entry> {
    let mut losses = Vec::new();
    let mut stack = Vec::<Children>::new();
    let mut raw_at = 0;
    for (order, event) in events.iter().enumerate() {
        match event {
            Event::Start(container, _) => {
                if let Some(parent) = stack.last_mut() {
                    parent.next(false, &mut losses);
                }
                let depth = stack.len();
                stack.push(Children {
                    order,
                    mode: mode(container),
                    depth,
                    terminal_blank: if terminal_blank {
                        TerminalBlank::Yes
                    } else {
                        TerminalBlank::No
                    },
                    ..Children::default()
                });
            }
            Event::End(_) => {
                if let Some(mut children) = stack.pop() {
                    children.finish(true, &mut losses);
                }
            }
            Event::Softbreak => {
                if let Some(children) = stack.last_mut() {
                    children.soft_break();
                }
            }
            Event::Str(text) => {
                let raw_image_text = raw_image_text_indices.get(raw_at) == Some(&order);
                raw_at += usize::from(raw_image_text);
                if let Some(children) = stack.last_mut() {
                    record_text(
                        children,
                        text,
                        raw_image_text,
                        cr_input,
                        matches!(events.get(order + 1), Some(Event::Softbreak)),
                        &mut losses,
                    );
                }
            }
            // Jotdown exposes attribute-only lines and blank lines as events;
            // neither is a child in the Djot tree inspected by carve-js.
            Event::Attributes(_) | Event::Blankline => {}
            _ => {
                if let Some(children) = stack.last_mut() {
                    children.next(false, &mut losses);
                }
            }
        }
    }
    losses.sort_by_key(|(parent, child, _)| (*parent, *child));
    losses.into_iter().map(|(_, _, entry)| entry).collect()
}
