//! Djot to HTML through jotdown: alerts, raw inlines and the event stream.

use super::{
    Sink, correct_djot_email, djot_heading_refs, djot_note_attrs, djot_note_depth, djot_notes,
    djot_space, djot_terminated, djot_unresolved, djot_words, encode_djot_destinations, escape,
    heading_section, mark_djot_list, mark_trailing_breaks, parenthesized_markers, placeholder,
    record_djot_whitespace_losses, render_djot_events, wrap_empty_heading,
};

/// A GitHub alert, a quote whose first line is `[!KIND]` alone, is the
/// admonition the 0.1 importer made of it (C2-A-066).
pub(super) fn alert<'a>(arena: &'a comrak::Arena<'a>, quote: comrak::nodes::Node<'a>) {
    use comrak::nodes::{NodeHtmlBlock, NodeValue};
    let Some(first) = quote.first_child() else {
        return;
    };
    if !matches!(first.data.borrow().value, NodeValue::Paragraph) {
        return;
    }
    let Some(lead) = first.first_child() else {
        return;
    };
    let kind = match &lead.data.borrow().value {
        NodeValue::Text(text) => match text.as_ref() {
            "[!NOTE]" => "note",
            "[!TIP]" => "tip",
            "[!IMPORTANT]" => "info",
            "[!WARNING]" => "warning",
            "[!CAUTION]" => "danger",
            _ => return,
        },
        _ => return,
    };
    let after = lead.next_sibling();
    match after.as_ref().map(|n| n.data.borrow().value.clone()) {
        None => first.detach(),
        // A hard break after the tag keeps the quote, as 0.1 did (carve#7027).
        Some(NodeValue::SoftBreak) => {
            lead.detach();
            if let Some(n) = after {
                n.detach();
            }
        }
        Some(_) => return,
    }
    let block =
        |literal: String| arena.alloc(NodeValue::HtmlBlock(NodeHtmlBlock::new(literal)).into());
    quote.insert_before(block(format!("<aside class=\"admonition {kind}\">\n")));
    let children: Vec<_> = quote.children().collect();
    for child in children {
        quote.insert_before(child);
    }
    quote.insert_before(block("</aside>\n".into()));
    quote.detach();
}

/// An empty Djot code event has no Carve spelling: a lone backtick stays text,
/// a longer one is dropped as C2-M-069 drops empty code (carve-js#5823, carve-rs#5218).
pub(super) fn record_terminal_note_attribute<'s>(
    notes: &mut djot_notes::Notes,
    parser: &mut std::iter::Peekable<
        impl Iterator<Item = (crate::jotdown::Event<'s>, std::ops::Range<usize>)>,
    >,
    event: &crate::jotdown::Event<'s>,
    span: &std::ops::Range<usize>,
    source: &str,
) {
    use crate::jotdown::{Container, Event};
    if notes.inside_note()
        && let Event::Attributes(attrs) = event
        && attrs.unique_pairs().next().is_some()
        && matches!(parser.peek(), Some((Event::End(Container::Paragraph), _)))
        && source[source[..span.start].rfind('\n').map_or(0, |at| at + 1)..span.start]
            .trim()
            .is_empty()
    {
        notes.dropped_groups.push(span.start);
    }
}

pub(super) fn next_djot_event<'s>(
    notes: &mut djot_notes::Notes,
    parser: &mut std::iter::Peekable<
        impl Iterator<Item = (crate::jotdown::Event<'s>, std::ops::Range<usize>)>,
    >,
    source: &'s str,
    space_marker: Option<&str>,
    comment_ends: &[usize],
) -> Option<crate::jotdown::Event<'s>> {
    use crate::jotdown::{Container, Event};
    let (mut event, span) = loop {
        let (event, span) = parser.next()?;
        if matches!(event, Event::Start(Container::Verbatim, _))
            && matches!(parser.peek(), Some((Event::End(Container::Verbatim), _)))
            && source.get(span.clone()) != Some("`")
        {
            parser.next();
            continue;
        }
        break (event, span);
    };
    record_terminal_note_attribute(notes, parser, &event, &span, source);
    notes.see(&event, &span, source);
    djot_space::mark_text(&mut event, source, span.start, space_marker, comment_ends);
    if matches!(event, Event::Start(Container::Verbatim, _))
        && matches!(parser.peek(), Some((Event::End(Container::Verbatim), _)))
    {
        parser.next();
        return Some(Event::Str(source[span].into()));
    }
    Some(event)
}

/// The jotdown events with offsets: word attributes on the 0.1.17 word (carve#7055),
/// unresolved references rewritten (carve-js#5909).
pub(super) fn djot_events<'a>(
    input: &'a str,
    losses: Option<&'a std::cell::RefCell<Vec<bool>>>,
    dropped: Option<&'a std::cell::RefCell<Vec<usize>>>,
) -> Box<dyn Iterator<Item = (crate::jotdown::Event<'a>, std::ops::Range<usize>)> + 'a> {
    let mut parser = crate::jotdown::Parser::new(input);
    if let Some(dropped) = dropped {
        parser.record_dropped_attributes(dropped);
    }
    let unresolved = input.contains("][") || nested_brackets(input);
    let headings = if unresolved {
        parser.heading_texts()
    } else {
        Vec::new()
    };
    let offsets = parser.into_offset_iter();
    if !djot_words::may_repair(input) {
        return if unresolved {
            Box::new(djot_unresolved::Stream::new(
                offsets, input, losses, headings,
            ))
        } else {
            Box::new(offsets)
        };
    }
    let events = djot_words::repair(offsets.collect(), input).into_iter();
    if unresolved {
        Box::new(djot_unresolved::Stream::new(
            events, input, losses, headings,
        ))
    } else {
        Box::new(events)
    }
}

/// A Djot link can contain another link without a reference tail. Such links
/// need the same HTML bridge as links with unresolved references.
pub(super) fn nested_brackets(input: &str) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    for byte in input.bytes() {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'[' if depth > 0 => return true,
            b'[' => depth = 1,
            b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

pub(super) fn push_djot_raw_inline(
    events: &mut Vec<crate::jotdown::Event<'_>>,
    format: &str,
    text: &str,
    inside_image: bool,
    raw_image_text_indices: &mut Vec<usize>,
) {
    use crate::jotdown::{Attributes, Container, Event};
    if inside_image {
        raw_image_text_indices.push(events.len());
        events.push(Event::Str(text.to_owned().into()));
        return;
    }
    let span = format!(
        r#"<span data-carve-raw="{}">{}</span>"#,
        escape(format),
        escape(text)
    );
    events.push(Event::Start(
        Container::RawInline {
            format: "html".into(),
        },
        Attributes::new(),
    ));
    events.push(Event::Str(span.into()));
    events.push(Event::End(Container::RawInline {
        format: "html".into(),
    }));
}

/// Djot to HTML with jotdown; raw content of every format is carried as in
/// Markdown, a start of 0 is kept (C2-B-041), and generated ids are
/// left out.
pub(super) fn djot_html(input: &str, sink: &mut Sink) -> String {
    let source = if terminal_blank_candidate(input) {
        let events = djot_events(input, None, None)
            .map(|(event, _)| event)
            .collect::<Vec<_>>();
        terminal_unclosed_code_source(input, &events).unwrap_or(input)
    } else {
        input
    };
    djot_html_inner(source, sink)
}

fn djot_html_inner(input: &str, sink: &mut Sink) -> String {
    use crate::jotdown::{Attributes, Container, Event};
    let terminated = djot_terminated(input);
    let input = terminated.as_ref();
    let mut events = Vec::new();
    let mut section: Option<(Container<'_>, Attributes<'_>)> = None;
    // Per open section, whether its element is written.
    let mut wrapped: Vec<bool> = Vec::new();
    let mut has_section_carrier = false;
    // The index of a heading start whose section is not written, and that section.
    let mut bare_heading: Option<(usize, Container<'_>)> = None;
    let mut note_depth = 0usize;
    let has_image = input.contains("![");
    let mut image_depth = 0usize;
    let mut raw_image_text_indices = Vec::new();
    let mut raw: Option<(String, String)> = None;
    let unresolved = std::cell::RefCell::new(Vec::new());
    let dropped = std::cell::RefCell::new(Vec::new());
    let mut parser = djot_events(input, Some(&unresolved), Some(&dropped)).peekable();
    let comment_ends = djot_space::comment_ends(input, sink.djot_space.is_some());
    while let Some(mut event) = next_djot_event(
        &mut sink.djot_notes,
        &mut parser,
        input,
        sink.djot_space.as_deref(),
        &comment_ends,
    ) {
        correct_djot_email(&mut event);
        if let Some((format, text)) = raw.as_mut() {
            let raw_events = (&mut events, &mut raw_image_text_indices);
            if raw_content(event, (format, text), raw_events, image_depth > 0, sink) {
                raw = None;
            }
            continue;
        }
        match event {
            Event::Start(Container::RawBlock { format } | Container::RawInline { format }, _) => {
                raw = Some((format.to_string(), String::new()));
            }
            Event::Start(c @ Container::Section { .. }, attrs) => {
                section = Some((c, attrs));
                wrapped.push(false);
            }
            Event::End(c @ Container::Section { .. }) => {
                if wrapped.pop() == Some(true) {
                    events.push(Event::End(c));
                }
            }
            // A heading outside a section carries the id jotdown generated; only an authored id is written.
            // carve#7053: a note heading keeps the Djot id, which Carve would number after the body's.
            Event::Start(Container::Heading { level, id, .. }, mut attrs) => {
                let (carrier, bare) =
                    heading_section(&mut events, section.take(), &mut wrapped, &mut attrs);
                has_section_carrier |= carrier;
                bare_heading = bare;
                let c = Container::Heading {
                    level,
                    has_section: note_depth == 0,
                    id,
                };
                events.push(Event::Start(c, attrs));
            }
            Event::Start(c @ Container::List { kind, tight }, mut attrs) => {
                mark_djot_list(kind, tight, &mut attrs);
                events.push(Event::Start(c, attrs));
            }
            end @ Event::End(Container::Heading { .. }) => {
                has_section_carrier |=
                    wrap_empty_heading(&mut events, bare_heading.take(), &mut wrapped);
                events.push(end);
            }
            other @ Event::Start(Container::Image(..), _) => {
                image_depth += 1;
                events.push(other);
            }
            other @ Event::End(Container::Image(..)) => {
                image_depth = image_depth.saturating_sub(1);
                events.push(other);
            }
            other => {
                note_depth = djot_note_depth(&other, note_depth);
                events.push(other);
            }
        }
    }
    drop(parser);
    let mut dropped = dropped.take();
    dropped.append(&mut sink.djot_notes.dropped_groups);
    dropped.sort_unstable();
    dropped.dedup();
    sink.djot_notes.dropped_groups = dropped;
    sink.djot_unresolved_losses = unresolved
        .borrow()
        .iter()
        .map(|&image| djot_unresolved::loss(image))
        .collect();
    record_djot_whitespace_losses(input, &events, &raw_image_text_indices, sink);
    sink.djot_marker_losses = parenthesized_markers(&events);
    render_djot_html(events, input, sink, has_section_carrier, has_image)
}

fn terminal_blank_candidate(input: &str) -> bool {
    let source = input.trim_end_matches(['\n', '\r']);
    let Some((_, last)) = source.rsplit_once('\n') else {
        return false;
    };
    matches!(last.trim(), "" | ">") && input.lines().any(container_code_opener)
}

/// Jotdown retains a final blank in an unclosed fenced code block. Reparse
/// without that source line so nested list and quote events follow the same rule.
fn terminal_unclosed_code_source<'a>(
    input: &'a str,
    events: &[crate::jotdown::Event<'_>],
) -> Option<&'a str> {
    use crate::jotdown::{Container, Event};
    let source = input.trim_end_matches(['\n', '\r']);
    let (before, last) = source.rsplit_once('\n')?;
    if !matches!(last.trim(), "" | ">")
        || before
            .lines()
            .last()
            .is_some_and(|line| line.trim_start().starts_with("```"))
    {
        return None;
    }
    let end = events
        .iter()
        .rposition(|event| matches!(event, Event::End(Container::CodeBlock { .. })))?;
    let mut host_depth = 0usize;
    for event in events.iter().take(end + 1) {
        match event {
            Event::Start(
                Container::Blockquote | Container::ListItem | Container::TaskListItem { .. },
                _,
            ) => host_depth += 1,
            Event::End(
                Container::Blockquote | Container::ListItem | Container::TaskListItem { .. },
            ) => host_depth = host_depth.saturating_sub(1),
            _ => {}
        }
    }
    if host_depth == 0 {
        return None;
    }
    if events
        .iter()
        .skip(end + 1)
        .any(|event| matches!(event, Event::Start(..) | Event::Str(..)))
    {
        return None;
    }
    Some(&input[..before.len() + 1])
}

fn container_code_opener(line: &str) -> bool {
    let Some(at) = line.find("```") else {
        return false;
    };
    let prefix = line[..at].trim_end();
    prefix.ends_with(['>', '-', '+', '*'])
        || prefix.chars().last().is_some_and(|last| {
            matches!(last, '.' | ')')
                && prefix[..prefix.len() - 1].ends_with(|c: char| c.is_ascii_digit())
        })
}

/// One event inside raw content: text gathers, and the end of the raw block
/// or inline writes it out. Returns whether the raw content ended.
fn raw_content<'s>(
    event: crate::jotdown::Event<'s>,
    (format, text): (&str, &mut String),
    (events, raw_image_text_indices): (&mut Vec<crate::jotdown::Event<'s>>, &mut Vec<usize>),
    inside_image: bool,
    sink: &mut Sink,
) -> bool {
    use crate::jotdown::{Attributes, Container, Event};
    match event {
        Event::Str(s) => text.push_str(&s.replace("\r\n", "\n")),
        Event::End(Container::RawBlock { .. }) => {
            let html = placeholder(sink, format, text);
            events.push(Event::Start(
                Container::RawBlock {
                    format: "html".into(),
                },
                Attributes::new(),
            ));
            events.push(Event::Str(format!("{html}\n").into()));
            events.push(Event::End(Container::RawBlock {
                format: "html".into(),
            }));
            return true;
        }
        Event::End(Container::RawInline { .. }) => {
            push_djot_raw_inline(events, format, text, inside_image, raw_image_text_indices);
            return true;
        }
        _ => {}
    }
    false
}

/// The marks the Djot events carry for the later passes, and their HTML.
fn render_djot_html(
    mut events: Vec<crate::jotdown::Event<'_>>,
    input: &str,
    sink: &mut Sink,
    has_section_carrier: bool,
    has_image: bool,
) -> String {
    events = mark_trailing_breaks(events, input, sink);
    sink.djot_heading_refs = djot_heading_refs::mark(&mut events, input);
    sink.djot_note_attrs = djot_note_attrs::capture(input, &mut events, &sink.djot_note_marker);
    encode_djot_destinations(&mut events);
    let marker = crate::jotdown::html::nested_link_marker(input);
    let html = render_djot_events(events, sink, has_section_carrier, has_image, &marker);
    sink.djot_nested_links = html.contains(&format!(" {marker}=")).then_some(marker);
    html
}
