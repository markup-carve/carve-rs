//! Djot destinations, note positions, breaks and reference numbering.

use super::{Sink, djot_note_slots, escape};
use std::collections::HashMap;

/// Correct jotdown's email-shaped autolinks with an explicit URI scheme at the HTML bridge.
pub(super) fn correct_djot_email(event: &mut crate::jotdown::Event<'_>) {
    use crate::jotdown::{Attributes, Container, Event, LinkType};
    let (destination, kind, attrs) = match event {
        Event::Start(Container::Link(destination, kind), attrs) => (destination, kind, Some(attrs)),
        Event::End(Container::Link(destination, kind)) => (destination, kind, None),
        _ => return,
    };
    if *kind != LinkType::Email || !djot_has_scheme(destination) {
        return;
    }
    *kind = LinkType::AutoLink;
    if let Some(attrs) = attrs {
        let angled = format!("<{destination}>");
        if destination
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.len() >= 2)
            && matches!(crate::inline::angle(&angled, 0), Some(crate::inline::Angle::Autolink { end, .. }) if end == angled.len())
        {
            attrs.extend(Attributes::try_from(r#"{data-carve-autolink=""}"#).unwrap_or_default());
        }
    }
}

pub(super) fn djot_has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|c| c.is_ascii_alphabetic())
        && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
}

/// Match carve-js#5875: Djot destinations are encoded before its HTML bridge renders them.
pub(super) fn encode_djot_destinations(events: &mut [crate::jotdown::Event<'_>]) {
    use crate::jotdown::{Container, Event, LinkType, SpanLinkType};
    for event in events {
        match event {
            Event::Start(Container::Link(dst, kind), _)
            | Event::End(Container::Link(dst, kind))
                if !matches!(
                    kind,
                    LinkType::Email | LinkType::Span(SpanLinkType::Unresolved)
                ) =>
            {
                encode_djot_destination(dst);
            }
            Event::Start(Container::Image(dst, kind), _)
            | Event::End(Container::Image(dst, kind))
                if *kind != SpanLinkType::Unresolved =>
            {
                encode_djot_destination(dst);
            }
            _ => {}
        }
    }
}

/// JavaScript's `\s` plus the quote, angle marks and backtick of the 0.1 Djot importer.
pub(super) fn djot_destination_unspellable(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000D}'
            | ' '
            | '"'
            | '<'
            | '>'
            | '`'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

pub(super) fn encode_djot_destination(destination: &mut std::borrow::Cow<'_, str>) {
    use std::fmt::Write as _;
    if !destination.chars().any(djot_destination_unspellable) {
        return;
    }
    let mut encoded = String::with_capacity(destination.len());
    for ch in destination.chars() {
        if djot_destination_unspellable(ch) {
            let mut utf8 = [0; 4];
            for byte in ch.encode_utf8(&mut utf8).bytes() {
                let _ = write!(encoded, "%{byte:02X}");
            }
        } else {
            encoded.push(ch);
        }
    }
    *destination = std::borrow::Cow::Owned(encoded);
}

/// The note nesting after `event`.
pub(super) fn djot_note_depth(event: &crate::jotdown::Event<'_>, depth: usize) -> usize {
    use crate::jotdown::{Container, Event};
    match event {
        Event::Start(Container::Footnote { .. }, _) => depth + 1,
        Event::End(Container::Footnote { .. }) => depth.saturating_sub(1),
        _ => depth,
    }
}

/// A single final definition already occupies the renderer's terminal note position.
pub(super) fn single_terminal_djot_note(input: &str) -> bool {
    let body = input.strip_suffix('\n').unwrap_or(input);
    let body = body.strip_suffix('\r').unwrap_or(body);
    let start = body.rfind('\n').map_or(0, |at| at + 1);
    let line = &body[start..];
    let before = &input[..start.saturating_sub(1)];
    let before = before.strip_suffix('\r').unwrap_or(before);
    starts_note_definition(line) && !line.contains('\r') && !has_note_definition(before)
}

pub(super) fn starts_note_definition(text: &str) -> bool {
    text.strip_prefix("[^").is_some_and(|label| {
        label
            .find([']', '\r', '\n'])
            .is_some_and(|end| end > 0 && label[end..].starts_with("]:"))
    })
}

/// Whether `[^label]:` occurs anywhere, in one pass over the bracket-free runs.
pub(super) fn has_note_definition(text: &str) -> bool {
    text.split(['\r', '\n']).any(|line| {
        let mut runs = line.split(']').peekable();
        while let Some(run) = runs.next() {
            if runs.peek().is_some_and(|next| next.starts_with(':'))
                && run.find("[^").is_some_and(|at| at + 2 < run.len())
            {
                return true;
            }
        }
        false
    })
}

/// A final backslash breaks the line in djot.js even without a newline after it.
pub(super) fn djot_terminated(input: &str) -> std::borrow::Cow<'_, str> {
    if !input.ends_with('\n') && input.trim_end_matches([' ', '\t']).ends_with('\\') {
        format!("{input}\n").into()
    } else {
        input.into()
    }
}

/// djot.js keeps a block-final hard break, which the HTML reading trims at a block edge; a raw
/// comment the input does not spell keeps it until `drop_break_marks` removes the comment.
pub(super) fn mark_trailing_breaks<'s>(
    events: Vec<crate::jotdown::Event<'s>>,
    input: &str,
    sink: &mut Sink,
) -> Vec<crate::jotdown::Event<'s>> {
    use crate::jotdown::{Attributes, Container, Event};
    if !input.contains('\\') {
        return events;
    }
    let ends_block = |at: usize| {
        for event in events.iter().skip(at + 1) {
            match event {
                Event::End(Container::Paragraph | Container::Heading { .. }) => return true,
                Event::End(c) if !c.is_block() => {}
                _ => return false,
            }
        }
        false
    };
    let targets: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|&(at, event)| matches!(event, Event::Hardbreak) && ends_block(at))
        .map(|(at, _)| at)
        .collect();
    if targets.is_empty() {
        return events;
    }
    let mut mark = String::from("<!--carve-hub-break-->");
    for index in 0.. {
        if !input.contains(&mark) {
            break;
        }
        mark = format!("<!--carve-hub-break-{index}-->");
    }
    let span = format!(r#"<span data-carve-raw="html">{}</span>"#, escape(&mark));
    let raw = || Container::RawInline {
        format: "html".into(),
    };
    let mut marked = Vec::with_capacity(events.len() + 3 * targets.len());
    let mut next = targets.iter().peekable();
    for (at, event) in events.into_iter().enumerate() {
        marked.push(event);
        if next.next_if(|&&target| target == at).is_some() {
            marked.push(Event::Start(raw(), Attributes::new()));
            marked.push(Event::Str(span.clone().into()));
            marked.push(Event::End(raw()));
        }
    }
    sink.djot_break = Some(mark);
    marked
}

pub(super) fn render_djot_events(
    events: Vec<crate::jotdown::Event<'_>>,
    sink: &mut Sink,
    has_section_carrier: bool,
    has_image: bool,
    marker: &str,
) -> String {
    if sink.djot_placed {
        if has_section_carrier {
            use crate::jotdown::{Container, Event};
            let sections = events.iter().filter(|event| {
                !matches!(
                    event,
                    Event::Start(Container::Section { .. }, _)
                        | Event::End(Container::Section { .. })
                )
            });
            if has_image {
                record_djot_note_positions_with_images(sections, sink);
            } else {
                record_djot_note_positions(sections, sink);
            }
        } else if has_image {
            record_djot_note_positions_with_images(events.iter(), sink);
        } else {
            record_djot_note_positions(events.iter(), sink);
        }
    }
    let events = if sink.djot_positions.is_empty() {
        events
    } else {
        djot_note_slots::mark(events, &sink.djot_note_marker)
    };
    let (html, note_like) =
        crate::jotdown::html::render_to_string_for_import(events.into_iter(), marker);
    sink.djot_note_like = note_like;
    html
}

/// References in alt text call no note (see the jotdown renderer).
#[derive(Default)]
pub(super) struct DjotImageState {
    depth: usize,
}

impl DjotImageState {
    fn keep(&mut self, event: &crate::jotdown::Event<'_>) -> bool {
        use crate::jotdown::{Container, Event};
        match event {
            Event::Start(Container::Image(..), _) => self.depth += 1,
            Event::End(Container::Image(..)) => self.depth = self.depth.saturating_sub(1),
            Event::FootnoteReference(..) => return self.depth == 0,
            _ => {}
        }
        true
    }
}

pub(super) fn record_djot_note_positions_with_images<'e, 's>(
    events: impl Iterator<Item = &'e crate::jotdown::Event<'s>>,
    sink: &mut Sink,
) where
    's: 'e,
{
    let mut image = DjotImageState::default();
    record_djot_note_positions(events.filter(|event| image.keep(event)), sink);
}

/// The HTML renderer emits notes in reference order, so retain only their
/// authored position among blocks and the renderer's reference numbering.
pub(super) fn record_djot_note_positions<'e, 's>(
    events: impl Iterator<Item = &'e crate::jotdown::Event<'s>>,
    sink: &mut Sink,
) where
    's: 'e,
{
    use crate::jotdown::{Container, Event};
    let mut flow_depth = 0usize;
    let mut blocks = 0usize;
    let mut note_stack = Vec::new();
    let mut main_refs = Vec::new();
    let mut note_refs: HashMap<String, Vec<String>> = HashMap::new();
    for event in events {
        match event {
            Event::Start(Container::Footnote { label }, _) => {
                let label = crate::chars::fold_label(label);
                sink.djot_positions.push((label.clone(), blocks));
                // A later definition replaces the earlier body and its references.
                note_refs.insert(label.clone(), Vec::new());
                note_stack.push(label);
            }
            Event::End(Container::Footnote { .. }) => {
                note_stack.pop();
            }
            Event::Start(Container::Document, _) | Event::End(Container::Document) => {}
            Event::Start(Container::LinkDefinition { .. }, _) => {
                flow_depth += 1;
            }
            Event::Start(_, _) => {
                if flow_depth == 0 && note_stack.is_empty() {
                    blocks += 1;
                }
                flow_depth += 1;
            }
            Event::End(_) => {
                flow_depth = flow_depth.saturating_sub(1);
            }
            Event::ThematicBreak(_) => {
                record_djot_break(&mut blocks, flow_depth, &note_stack);
            }
            Event::FootnoteReference(label, _) => {
                let label = crate::chars::fold_label(label);
                if let Some(note) = note_stack.last() {
                    note_refs.entry(note.clone()).or_default().push(label);
                } else {
                    main_refs.push(label);
                }
            }
            _ => {}
        }
    }
    let defined = defined_djot_labels(&sink.djot_positions);
    number_djot_refs(main_refs, note_refs, &defined, &mut sink.djot_numbers);
}

/// Each definition label once, in the order of its first definition.
pub(super) fn defined_djot_labels(positions: &[(String, usize)]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    positions
        .iter()
        .filter(|(label, _)| seen.insert(label.as_str()))
        .map(|(label, _)| label.clone())
        .collect()
}

pub(super) fn record_djot_break(blocks: &mut usize, flow_depth: usize, note_stack: &[String]) {
    if flow_depth == 0 && note_stack.is_empty() {
        *blocks += 1;
    }
}

/// Mirrors the renderer: references in reading order, then each unreferenced definition in
/// definition order, each followed by the references its note body reaches.
pub(super) fn number_djot_refs(
    mut main_refs: Vec<String>,
    mut note_refs: HashMap<String, Vec<String>>,
    defined: &[String],
    numbers: &mut HashMap<String, usize>,
) {
    let mut at = 0;
    let mut unreferenced = defined.iter();
    loop {
        if at == main_refs.len() {
            match unreferenced.find(|label| !numbers.contains_key(*label)) {
                Some(label) => main_refs.push(label.clone()),
                None => break,
            }
        }
        let Some(label) = main_refs.get(at).cloned() else {
            break;
        };
        at += 1;
        if numbers.contains_key(&label) {
            continue;
        }
        numbers.insert(label.clone(), numbers.len() + 1);
        if let Some(more) = note_refs.remove(&label) {
            main_refs.extend(more);
        }
    }
}

/// C2-M-026, C2-M-027: djot.js gives an authored id and every other attribute to the section, so the
/// importer drops and reports the rest; without an id they stay on the heading.
pub(super) fn open_section<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    (section, more): (
        crate::jotdown::Container<'s>,
        crate::jotdown::Attributes<'s>,
    ),
    wrapped: &mut [bool],
    heading: &mut crate::jotdown::Attributes<'s>,
) -> bool {
    if more.contains_key("id") && more.unique_pairs().any(|(key, _)| key != "id") {
        events.push(crate::jotdown::Event::Start(section, more));
        if let Some(w) = wrapped.last_mut() {
            *w = true;
        }
        true
    } else {
        heading.extend(more);
        false
    }
}
