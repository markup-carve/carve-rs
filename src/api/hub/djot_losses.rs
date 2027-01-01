//! Heading sections, whitespace and line-ending losses of a Djot import.

use super::{Sink, djot_events, djot_whitespace_loss, open_section};

/// Opens the pending section of a heading: whether it is written, and if not, where the heading starts.
pub(super) fn heading_section<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    section: Option<(
        crate::jotdown::Container<'s>,
        crate::jotdown::Attributes<'s>,
    )>,
    wrapped: &mut [bool],
    heading: &mut crate::jotdown::Attributes<'s>,
) -> (bool, Option<(usize, crate::jotdown::Container<'s>)>) {
    let Some(open) = section else {
        return (false, None);
    };
    let container = open.0.clone();
    if open_section(events, open, wrapped, heading) {
        (true, None)
    } else {
        (false, Some((events.len(), container)))
    }
}

/// djot.js keeps the section of an empty heading, which the import then reports.
pub(super) fn wrap_empty_heading<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    bare: Option<(usize, crate::jotdown::Container<'s>)>,
    wrapped: &mut [bool],
) -> bool {
    use crate::jotdown::{Attributes, Event};
    let Some((at, container)) = bare else {
        return false;
    };
    if !events
        .iter()
        .skip(at + 1)
        .all(|e| matches!(e, Event::Attributes(..) | Event::Escape))
    {
        return false;
    }
    // The section exists to carry the empty heading through the HTML bridge.
    // Its parser-generated id is not an authored heading attribute.
    let container = match container {
        crate::jotdown::Container::Section { .. } => {
            crate::jotdown::Container::Section { id: "".into() }
        }
        other => other,
    };
    events.insert(at, Event::Start(container, Attributes::new()));
    if let Some(w) = wrapped.last_mut() {
        *w = true;
    }
    true
}

pub(super) fn record_djot_whitespace_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    raw_image_text_indices: &[usize],
    sink: &mut Sink,
) {
    if !djot_whitespace_loss::may_lose(input) {
        return;
    }
    let cr_input = input.contains('\r');
    let (internal_blank, terminal_blank) = if cr_input {
        cr_blank_lines(input)
    } else {
        (false, false)
    };
    let mut losses =
        djot_whitespace_loss::report(events, raw_image_text_indices, cr_input, terminal_blank);
    if cr_input {
        losses = reconcile_cr_losses(input, events, losses, internal_blank, terminal_blank);
    }
    if cr_input {
        let elided = djot_whitespace_loss::elided_attribute_breaks(input);
        losses = merge_elided_losses(losses, elided);
    }
    sink.djot_whitespace_losses = losses;
}

pub(super) fn merge_elided_losses(
    losses: Vec<crate::api::Entry>,
    elided: Vec<(usize, crate::api::Entry)>,
) -> Vec<crate::api::Entry> {
    let mut result = Vec::with_capacity(losses.len() + elided.len());
    let mut events = losses.into_iter();
    let mut copied = 0usize;
    for (position, entry) in elided {
        while copied < position {
            let Some(event) = events.next() else {
                break;
            };
            result.push(event);
            copied += 1;
        }
        result.push(entry);
    }
    result.extend(events);
    result
}

pub(super) fn reconcile_cr_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    mut losses: Vec<crate::api::Entry>,
    internal_blank: bool,
    terminal_blank: bool,
) -> Vec<crate::api::Entry> {
    // Jotdown keeps some CR in text and elides attribute metadata.
    // Compare both event walks for reporting without changing the import.
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let normalized_events: Vec<_> = djot_events(&normalized, None, None)
        .map(|(event, _)| event)
        .collect();
    let normalized_losses = djot_whitespace_loss::report(&normalized_events, &[], false, false);
    if cr_block_trailing(input, events, &losses, &normalized_losses) {
        if losses.is_empty() {
            losses = normalized_losses;
        }
        if let Some(first) = losses.first_mut() {
            first.message = "Djot trailing soft break removed".into();
        }
        return losses;
    }
    if terminal_blank
        && input.contains("\r\n")
        && losses.is_empty()
        && normalized_losses.is_empty()
        && last_djot_block_is_wrapped(events)
        && djot_whitespace_loss::single_content_before_trailing_attributes(input)
    {
        return vec![djot_whitespace_loss::terminal_wrapped_loss(input)];
    }
    if prefer_normalized_cr_losses(
        input,
        events,
        &losses,
        &normalized_losses,
        internal_blank,
        terminal_blank,
    ) {
        let mut leading: Vec<_> = losses
            .into_iter()
            .take_while(|entry| entry.message == "Djot leading soft break removed")
            .collect();
        if !leading.is_empty()
            && !normalized_losses.is_empty()
            && !normalized_losses
                .iter()
                .any(|entry| entry.message == "Djot leading soft break removed")
        {
            leading.extend(normalized_losses);
            return leading;
        }
        return normalized_losses;
    }
    losses
}

pub(super) fn cr_block_trailing(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    losses: &[crate::api::Entry],
    normalized: &[crate::api::Entry],
) -> bool {
    let extra = |entries: &[crate::api::Entry]| {
        entries.len() == 1
            && entries
                .first()
                .is_some_and(|entry| entry.message == "Djot extra soft break removed")
    };
    input.contains("\r\n")
        && last_djot_block_is_wrapped(events)
        && djot_whitespace_loss::trailing_attribute_line(input)
        && djot_whitespace_loss::single_content_before_trailing_attributes(input)
        && (extra(losses) || extra(normalized))
}

pub(super) fn last_djot_block_is_wrapped(events: &[crate::jotdown::Event<'_>]) -> bool {
    use crate::jotdown::{Container, Event};
    let mut wrappers = 0usize;
    let mut last = false;
    for event in events {
        match event {
            Event::Start(Container::Blockquote | Container::List { .. }, _) => wrappers += 1,
            Event::End(Container::Blockquote | Container::List { .. }) => {
                wrappers = wrappers.saturating_sub(1);
            }
            Event::Start(Container::Heading { .. }, _) => last = true,
            Event::Start(Container::Paragraph, _) => last = wrappers > 0,
            _ => {}
        }
    }
    last
}

pub(super) fn prefer_normalized_cr_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    losses: &[crate::api::Entry],
    normalized: &[crate::api::Entry],
    internal_blank: bool,
    terminal_blank: bool,
) -> bool {
    let mixed_terminal_blank = terminal_blank
        && input.contains('\n')
        && normalized.is_empty()
        && losses
            .iter()
            .all(|entry| entry.message == "Djot trailing soft break removed");
    let normalized_extra = normalized
        .iter()
        .any(|entry| entry.message == "Djot extra soft break removed");
    let original_extra = losses
        .iter()
        .any(|entry| entry.message == "Djot extra soft break removed");
    internal_blank
        || mixed_terminal_blank
        || normalized.len() > losses.len()
        || (input.contains('\n')
            && !last_djot_block_is_wrapped(events)
            && normalized.len() == losses.len()
            && normalized_extra
            && !original_extra)
        || (terminal_blank
            && normalized.len() == losses.len()
            && normalized_extra
            && !original_extra)
}

pub(super) fn cr_blank_lines(input: &str) -> (bool, bool) {
    let bytes = input.as_bytes();
    let mut internal = false;
    let mut terminal = false;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\r' {
            continue;
        }
        let mut next = at + 1;
        while matches!(bytes.get(next), Some(b' ' | b'\t')) {
            next += 1;
        }
        if bytes.get(next) == Some(&b'\r') {
            internal |= next + 1 < bytes.len();
            terminal |= next + 1 == bytes.len();
        }
    }
    (internal, terminal)
}

pub(super) fn mark_djot_list(
    kind: crate::jotdown::ListKind,
    tight: bool,
    attrs: &mut crate::jotdown::Attributes<'_>,
) {
    use crate::jotdown::{Attributes, ListKind, OrderedListStyle};
    if tight {
        attrs.extend(Attributes::try_from(r#"{data-carve-tight=""}"#).unwrap_or_default());
    }
    if let ListKind::Ordered { start, style, .. } = kind {
        if start == 0 {
            attrs.extend(Attributes::try_from("{start=0}").unwrap_or_default());
        }
        if matches!(style, OrderedListStyle::Paren) {
            attrs.extend(Attributes::try_from(r#"{data-delim=")"}"#).unwrap_or_default());
        }
    }
}

/// The losses of [`parenthesized_marker`] in source order. A note defined again keeps only the
/// definition that ends last, as the renderer does, so the lists of the others are not written.
pub(super) fn parenthesized_markers(
    events: &[crate::jotdown::Event<'_>],
) -> Vec<crate::api::Entry> {
    use crate::jotdown::{Container, Event};
    type Found = Vec<(usize, crate::api::Entry)>;
    let mut body = Found::new();
    let mut open: Vec<Found> = Vec::new();
    let mut notes: std::collections::HashMap<&str, Found> = std::collections::HashMap::new();
    for (at, event) in events.iter().enumerate() {
        match event {
            Event::Start(Container::Footnote { .. }, _) => open.push(Found::new()),
            Event::End(Container::Footnote { label }) => {
                notes.insert(label, open.pop().unwrap_or_default());
            }
            Event::Start(Container::List { kind, .. }, _) => {
                let found = open.last_mut().unwrap_or(&mut body);
                found.extend(parenthesized_marker(*kind).map(|entry| (at, entry)));
            }
            _ => {}
        }
    }
    body.extend(notes.into_values().flatten());
    body.sort_unstable_by_key(|&(at, _)| at);
    body.into_iter().map(|(_, entry)| entry).collect()
}

/// Carve has the delimiters `.` and `)`; the third one of Djot is written as `.` (carve-js#6958).
fn parenthesized_marker(kind: crate::jotdown::ListKind) -> Option<crate::api::Entry> {
    use crate::jotdown::{ListKind, OrderedListNumbering, OrderedListStyle};
    let ListKind::Ordered {
        numbering,
        style: OrderedListStyle::ParenParen,
        ..
    } = kind
    else {
        return None;
    };
    let style = match numbering {
        OrderedListNumbering::Decimal => '1',
        OrderedListNumbering::AlphaLower => 'a',
        OrderedListNumbering::AlphaUpper => 'A',
        OrderedListNumbering::RomanLower => 'i',
        OrderedListNumbering::RomanUpper => 'I',
    };
    Some(crate::api::Entry {
        code: "import-element-mapped".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: format!("Djot list delimiter ({style}) has no counterpart in Carve"),
        path: None,
        range: None,
        file: None,
        foreign_type: Some("djot".into()),
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
        assessment: None,
    })
}
