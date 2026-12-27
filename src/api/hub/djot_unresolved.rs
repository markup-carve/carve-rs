//! carve-js#5909: djot.js renders a reference without a definition as a bare
//! `<a>` or `<img>`, which loses the text the 0.1 importer kept; the C2-H-114
//! reference carriers give it back as a Carve reference with no definition.

use crate::jotdown::{
    AttributeKind, AttributeValue, Attributes, Container, Event, LinkType, SpanLinkType,
};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::ops::{Range, RangeInclusive};

type Spanned<'s> = (Event<'s>, Range<usize>);

/// `suffix` is set when no label spells the key: Carve reads `[x][ ]` as text, so
/// the brackets stay text around the label.
struct Reference {
    key: String,
    collapsed: bool,
    suffix: Option<String>,
    /// A nested link in the label makes the unresolved reference plain text.
    plain_text: bool,
}

impl Reference {
    /// Whether djot.js import reports the element as lost: a link whose key spells a link
    /// was no element to lose, and an image without a key or suffix stays an image.
    fn loses_element(&self, image: bool) -> bool {
        if image {
            return !self.key.is_empty() || self.suffix.is_some();
        }
        !self.plain_text || !spells_link(&self.key)
    }
}

/// Whether `key` holds `[text](destination)` on one line (carve-js `reportUnresolvedLoss`).
fn spells_link(key: &str) -> bool {
    key.lines().any(|line| {
        let last_close = line.rfind(')').unwrap_or_default();
        line.match_indices("](").any(|(at, _)| {
            let text = line
                .get(..at)
                .and_then(|before| before.rsplit(']').next())
                .is_some_and(|text| text.find('[').is_some_and(|open| open + 1 < text.len()));
            text && last_close > at + 2 && line.as_bytes().get(at + 2) != Some(&b')')
        })
    })
}

/// The events with each unresolved reference rewritten; only a reference is buffered.
pub(super) struct Stream<'a, 's, I> {
    events: I,
    input: &'a str,
    queue: VecDeque<Spanned<'s>>,
    /// carve#7232: per unresolved reference that loses its element, whether it is an image.
    losses: Option<&'a RefCell<Vec<bool>>>,
    headings: Headings,
    /// carve#7237: the attribute that marks a nested link.
    marker: String,
    /// The resolved images around the next event.
    images: usize,
}

/// carve#7231: the native heading keys, read once a link needs them.
struct Headings {
    texts: Vec<String>,
    keys: Option<HashSet<String>>,
}

impl Headings {
    /// Whether the written key names a heading once NUL reads as U+FFFD (C2-B-218, C2-I-084).
    fn shadow(&mut self, key: &str) -> bool {
        if self.texts.is_empty() {
            return false;
        }
        let keys = self.keys.get_or_insert_with(|| {
            self.texts
                .iter()
                .map(|text| nfc(&crate::chars::fold_label(&text.replace('\0', "\u{FFFD}"))))
                .collect()
        });
        let arena = crate::Arena::new();
        keys.contains(&crate::resolve::heading_key_plain(
            &key.replace('\0', "\u{FFFD}"),
            &arena,
        ))
    }
}

fn nfc(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    text.nfc().collect()
}

impl<'a, 's, I: Iterator<Item = Spanned<'s>>> Stream<'a, 's, I> {
    pub(super) fn new(
        events: I,
        input: &'a str,
        losses: Option<&'a RefCell<Vec<bool>>>,
        headings: Vec<String>,
    ) -> Self {
        Self {
            events,
            input,
            queue: VecDeque::new(),
            losses,
            headings: Headings {
                texts: headings,
                keys: None,
            },
            marker: crate::jotdown::html::nested_link_marker(input),
            images: 0,
        }
    }
}

/// The loss djot.js import reports for an unresolved reference (carve#7232).
pub(super) fn loss(image: bool) -> crate::api::Entry {
    crate::api::Entry {
        code: "structure-unspellable".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: if image {
            "An unresolved Djot image reference loses its image element."
        } else {
            "An unresolved Djot reference loses its link element."
        }
        .into(),
        path: None,
        range: None,
        file: None,
        foreign_type: Some("djot".into()),
        included_by: Vec::new(),
        holds_fallback: false,
        assessment: None,
    }
}

impl<'s, I: Iterator<Item = Spanned<'s>>> Iterator for Stream<'_, 's, I> {
    type Item = Spanned<'s>;

    fn next(&mut self) -> Option<Spanned<'s>> {
        if let Some(event) = self.queue.pop_front() {
            return Some(event);
        }
        let event = self.events.next()?;
        let link = matches!(event.0, Event::Start(Container::Link(..), _));
        if unresolved(&event.0).is_none() && !link {
            match event.0 {
                Event::Start(Container::Image(..), _) => self.images += 1,
                Event::End(Container::Image(..)) => self.images = self.images.saturating_sub(1),
                _ => {}
            }
            return Some(event);
        }
        let mut node = vec![event];
        let mut depth = 1usize;
        while depth > 0 {
            let Some(event) = self.events.next() else {
                break;
            };
            match event.0 {
                Event::Start(..) => depth += 1,
                Event::End(..) => depth -= 1,
                _ => {}
            }
            node.push(event);
        }
        let mut losses = Vec::new();
        let textual = rewrite(
            &mut node,
            self.input,
            &mut losses,
            &mut self.headings,
            self.images,
        );
        nest(&mut node, self.input, &self.marker, &textual);
        if let Some(found) = self.losses {
            found.borrow_mut().extend(losses);
        }
        self.queue.extend(node);
        self.queue.pop_front()
    }
}

/// The containers around the event `rewrite` reads.
#[derive(Default)]
struct Around {
    images: usize,
    links: Vec<usize>,
    /// The starts of the links that directly hold a reference written as text.
    textual: HashSet<usize>,
}

impl Around {
    fn step(&mut self, index: usize, event: Option<&Event<'_>>) {
        match event {
            Some(Event::Start(Container::Image(..), _)) => self.images += 1,
            Some(Event::End(Container::Image(..))) => self.images = self.images.saturating_sub(1),
            Some(Event::Start(Container::Link(..), _)) => self.links.push(index),
            Some(Event::End(Container::Link(..))) => {
                self.links.pop();
            }
            _ => {}
        }
    }
}

/// Rewrites every unresolved reference link or image Carve can spell. A link always loses its
/// element; an image loses it when it is spelled as a reference (carve#7232, as carve-js).
/// Returns the starts of the links that directly hold a reference written as text.
fn rewrite(
    events: &mut Vec<Spanned<'_>>,
    input: &str,
    losses: &mut Vec<bool>,
    headings: &mut Headings,
    images: usize,
) -> HashSet<usize> {
    let mut around = Around {
        images,
        ..Around::default()
    };
    let mut index = 0;
    while let Some((event, _)) = events.get(index) {
        if let Some((image, tag)) = unresolved(event) {
            let close = closing(events, index);
            let reference = events
                .get(index..=close)
                .and_then(|node| spelling(node, image, &tag, input));
            if reference
                .as_ref()
                .map_or(!image, |r| r.loses_element(image))
            {
                losses.push(image);
            }
            if !image && reference.as_ref().is_some_and(|r| r.plain_text) && around.images == 0 {
                flatten_plain_reference(events, input, index..=close);
                if let Some(&link) = around.links.last() {
                    around.textual.insert(link);
                }
                index += 1;
                continue;
            }
            // The alt text of the image around it is the plain text of the reference.
            if let Some(reference) = reference.filter(|_| around.images == 0) {
                if image {
                    losses.extend(
                        events
                            .get(index + 1..close)
                            .map(inner_links)
                            .unwrap_or_default(),
                    );
                }
                let text = write_reference(events, input, index..close, image, reference, headings);
                if text && let Some(&link) = around.links.last() {
                    around.textual.insert(link);
                }
            }
        }
        around.step(index, events.get(index).map(|(event, _)| event));
        index += 1;
    }
    around.textual
}

/// A nested destination makes the outer reference brackets literal. Keep the
/// first label's parsed inline events and flatten only the outer delimiters.
fn flatten_plain_reference(
    events: &mut Vec<Spanned<'_>>,
    input: &str,
    node: RangeInclusive<usize>,
) {
    let start = *node.start();
    let end = *node.end();
    let Some((_, first)) = events.get(start) else {
        return;
    };
    let Some((_, last)) = events.get(end) else {
        return;
    };
    let opening = first.clone();
    let closing = last.clone();
    let (Some(prefix), Some(suffix)) = (input.get(opening.clone()), input.get(closing.clone()))
    else {
        return;
    };
    if let Some(slot) = events.get_mut(start) {
        *slot = (
            Event::Str(super::djot_plain_text::decode(prefix).into()),
            opening,
        );
    }
    if let Some(slot) = events.get_mut(end) {
        *slot = (
            Event::Str(super::djot_plain_text::decode(suffix).into()),
            closing,
        );
    }
}

/// The losses of the references in an image whose events give way to its alt text.
fn inner_links(events: &[Spanned<'_>]) -> Vec<bool> {
    let inner = events.iter().filter_map(|(event, _)| unresolved(event));
    inner
        .map(|(image, _)| image)
        .filter(|image| !image)
        .collect()
}

/// Writes the reference at `node` with its carriers or as text; returns whether it is text.
fn write_reference(
    events: &mut Vec<Spanned<'_>>,
    input: &str,
    node: Range<usize>,
    image: bool,
    reference: Reference,
    headings: &mut Headings,
) -> bool {
    let Reference {
        key,
        collapsed,
        suffix,
        plain_text: _,
    } = reference;
    if let Some(suffix) = suffix {
        write_suffix(events, input, node, image, &suffix);
        return true;
    }
    // carve#7231: as literal text, so Carve does not link the heading djot.js left alone.
    if !image && shadowed(headings, events, node.clone(), input, &key, collapsed) {
        let suffix = events
            .get(node.end)
            .and_then(|(_, span)| input.get(span.clone()))
            .unwrap_or("]")
            .to_owned();
        write_suffix(events, input, node, false, &suffix);
        return true;
    }
    if let Some((Event::Start(_, attrs), _)) = events.get_mut(node.start)
        && !key.is_empty()
    {
        push_pair(attrs, "data-carve-ref", &key);
        if collapsed {
            push_pair(attrs, "data-carve-ref-collapsed", "");
        }
    }
    if image {
        write_alt(events, input, node);
    }
    false
}

/// carve#7298: the writer respells a collapsed label's formatting, so its lookup text is the label's plain text.
fn shadowed(
    headings: &mut Headings,
    events: &[Spanned<'_>],
    node: Range<usize>,
    input: &str,
    key: &str,
    collapsed: bool,
) -> bool {
    if headings.texts.is_empty() {
        return false;
    }
    match events.get(node.start..=node.end) {
        Some(label) if collapsed => headings.shadow(&plain_text(label, input, NoteText::All)),
        _ => headings.shadow(key),
    }
}

/// carve#7237: the HTML parser splits nested anchors, so a link inside another
/// one is written as a span the importer turns back into a link, and a
/// reference link around an unresolved one carries its key (C2-I-072): Carve
/// keys a collapsed reference by its written text, which holds the inner brackets.
fn nest(events: &mut [Spanned<'_>], input: &str, marker: &str, textual: &HashSet<usize>) {
    let mut open: Vec<(usize, bool)> = Vec::new();
    for index in 0..events.len() {
        let Some((event, _)) = events.get(index) else {
            break;
        };
        match event {
            // djot.js writes an autolink or an email as its own node, outside the link override.
            Event::Start(Container::Link(_, LinkType::Span(_)), _) => open.push((index, false)),
            Event::End(Container::Link(_, kind @ LinkType::Span(_))) => {
                let kind = *kind;
                let Some((start, within)) = open.pop() else {
                    continue;
                };
                let within = within || textual.contains(&start);
                let unresolved = kind == LinkType::Span(SpanLinkType::Unresolved);
                if within && kind == LinkType::Span(SpanLinkType::Reference) {
                    let key = events
                        .get(start..=index)
                        .and_then(|node| reference_key(node, input));
                    if let (Some(key), Some((Event::Start(_, attrs), _))) =
                        (key, events.get_mut(start))
                    {
                        push_pair(attrs, "data-carve-ref", &key);
                    }
                }
                let Some(parent) = open.last_mut() else {
                    continue;
                };
                parent.1 |= within || unresolved;
                if let Some((Event::Start(_, attrs), _)) = events.get_mut(start)
                    && !(unresolved && attrs.is_empty())
                {
                    attrs.push((
                        AttributeKind::Pair {
                            key: marker.to_string().into(),
                        },
                        AttributeValue::from(""),
                    ));
                }
            }
            _ => {}
        }
    }
}

/// The reference djot.js reads for the link `node`: its label, or for a
/// collapsed reference its text.
fn reference_key(node: &[Spanned<'_>], input: &str) -> Option<String> {
    let close = &node.last()?.1;
    let end = label_close(input, close)?;
    let label = input.get(close.start + 2..end)?;
    let key = if label.is_empty() {
        djot_reference(&plain_text(node, input, NoteText::All))
    } else {
        djot_reference(label)
    };
    (!key.is_empty()).then_some(key)
}

/// An unresolved end writes no `src`; the alt text is the one the 0.1 importer wrote.
fn write_alt(events: &mut Vec<Spanned<'_>>, input: &str, node: Range<usize>) {
    let Some(alt) = events
        .get(node.start..=node.end)
        .map(|n| plain_text(n, input, NoteText::EscapedBracket))
    else {
        return;
    };
    let (Some((open, open_span)), Some((_, close_span))) =
        (events.get(node.start), events.get(node.end))
    else {
        return;
    };
    let start = (retype_image(open), open_span.clone());
    let text = (Event::Str(alt.into()), open_span.end..close_span.start);
    let end = (
        Event::End(Container::Image("".into(), SpanLinkType::Unresolved)),
        close_span.clone(),
    );
    events.splice(node.start..=node.end, [start, text, end]);
}

fn unresolved(event: &Event<'_>) -> Option<(bool, String)> {
    match event {
        Event::Start(Container::Link(tag, LinkType::Span(SpanLinkType::Unresolved)), _) => {
            Some((false, tag.to_string()))
        }
        Event::Start(Container::Image(tag, SpanLinkType::Unresolved), _) => {
            Some((true, tag.to_string()))
        }
        _ => None,
    }
}

fn retype_image<'s>(event: &Event<'s>) -> Event<'s> {
    match event {
        Event::Start(_, attrs) => Event::Start(
            Container::Image("".into(), SpanLinkType::Reference),
            attrs.clone(),
        ),
        other => other.clone(),
    }
}

/// The index of the `End` closing the container opened at `open`.
fn closing(events: &[Spanned<'_>], open: usize) -> usize {
    let mut depth = 0usize;
    for (index, (event, _)) in events.iter().enumerate().skip(open) {
        match event {
            Event::Start(..) => depth += 1,
            Event::End(..) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index;
                }
            }
            _ => {}
        }
    }
    events.len().saturating_sub(1)
}

fn push_pair(attrs: &mut Attributes<'_>, key: &'static str, value: &str) {
    // An attribute value reads `\` as an escape; doubling keeps it literal.
    let raw = value.replace('\\', "\\\\");
    attrs.push((
        AttributeKind::Pair { key: key.into() },
        AttributeValue::from(raw),
    ));
}

/// djot.js keys a reference by its label trimmed, inner whitespace one space.
fn djot_reference(tag: &str) -> String {
    tag.trim()
        .split([' ', '\t', '\r', '\n'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Carve folds a label's runs of space, tab and line feed to one space and trims it.
fn fold_label(source: &str) -> String {
    source
        .split([' ', '\t', '\n'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A nested link contributes its text to the Djot key, not its bracket syntax.
fn collapsed_label(
    node: &[Spanned<'_>],
    input: &str,
    image: bool,
    start: usize,
    end: usize,
) -> Option<String> {
    let unresolved_link = node.iter().skip(1).any(|(event, _)| {
        matches!(
            event,
            Event::Start(
                Container::Link(_, LinkType::Span(SpanLinkType::Unresolved)),
                _
            )
        )
    });
    if image || unresolved_link {
        Some(plain_text(node, input, NoteText::All))
    } else {
        input
            .get(start + 1..end.checked_sub(2)?)
            .map(str::to_string)
    }
}

/// The written key and form of a reference, from its source span.
fn spelling(node: &[Spanned<'_>], image: bool, tag: &str, input: &str) -> Option<Reference> {
    let start = node.first()?.1.start;
    let close = &node.last()?.1;
    let end = label_close(input, close)?;
    let collapsed = end == close.start + 2;
    // Carve keys a collapsed link by its label as written and a collapsed image by its alt text.
    let key = if collapsed {
        fold_label(&collapsed_label(node, input, image, start, end)?)
    } else {
        djot_reference(tag)
    };
    // A link in the reference label has its own brackets and destination.
    // The HTML bridge cannot keep that nested link inside an unresolved one;
    // retain the complete source tail once as text.
    if input.get(node.last()?.1.start..=end)?.contains("](") {
        let close_end = node.last()?.1.end.max(end + 1);
        return Some(Reference {
            key,
            collapsed,
            suffix: Some(input.get(node.last()?.1.start..close_end)?.to_string()),
            plain_text: true,
        });
    }
    if !key.is_empty() {
        return keyed_reference(key, collapsed, image, start, end, node.last()?.1.end, input);
    }
    empty_key_reference(key, collapsed, image, end, input)
}

fn empty_key_reference(
    key: String,
    collapsed: bool,
    image: bool,
    end: usize,
    input: &str,
) -> Option<Reference> {
    // Carve reads `[x][ ]` as text, but attributes after it as a span; djot.js
    // then writes the image with its alt text.
    if input.as_bytes().get(end + 1) == Some(&b'{') {
        return image.then_some(Reference {
            key,
            collapsed: false,
            suffix: None,
            plain_text: false,
        });
    }
    let open = input.get(..end)?.rfind('[')?.checked_sub(1)?;
    Some(Reference {
        key,
        collapsed,
        suffix: Some(input.get(open..=end)?.to_string()),
        plain_text: false,
    })
}

fn keyed_reference(
    key: String,
    collapsed: bool,
    image: bool,
    start: usize,
    end: usize,
    close_end: usize,
    input: &str,
) -> Option<Reference> {
    let written = input.get(start + 1..end.saturating_sub(2));
    if let Some(suffix) = kept_brackets(&key, written.filter(|_| collapsed), image) {
        let attributes = input.get(end + 1..close_end).unwrap_or_default();
        return Some(Reference {
            key,
            collapsed,
            suffix: Some(suffix + attributes),
            plain_text: false,
        });
    }
    (fold_label(&key) == key).then_some(Reference {
        key,
        collapsed,
        suffix: None,
        plain_text: false,
    })
}

/// C2-I-077: where no Carve label holds the key, the brackets stay text.
fn kept_brackets(key: &str, collapsed: Option<&str>, image: bool) -> Option<String> {
    if let Some(text) = collapsed {
        let comment = !image && crate::label_keys::holds_comment(&fold_label(text));
        return comment.then(|| "][]".to_string());
    }
    crate::label_keys::unspellable_key(key).then(|| format!("][{key}]"))
}

/// The closing `]` of the reference label in the end event's `span`, which also covers the
/// attributes after it. A `]` in code, an autolink or a destination of the label closes nothing.
fn label_close(input: &str, span: &Range<usize>) -> Option<usize> {
    let label = span.start + 2;
    let text = input.get(label..span.end)?;
    // The attributes may go on over quoted lines, whose markers jotdown does not see.
    let read = if text.contains('\n') {
        let lines = text
            .split('\n')
            .map(|line| line.trim_start_matches([' ', '\t', '>']));
        std::borrow::Cow::Owned(lines.collect::<Vec<_>>().join("\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    let closer = read
        .match_indices(']')
        .position(|(at, _)| read.get(at + 1..).is_some_and(only_attributes))?;
    let (at, _) = text.match_indices(']').nth(closer)?;
    Some(label + at)
}

fn only_attributes(mut rest: &str) -> bool {
    while rest.starts_with('{') {
        let len = crate::jotdown::attribute_block_len(rest);
        if len == 0 {
            return false;
        }
        rest = rest.get(len..).unwrap_or_default();
    }
    rest.is_empty()
}

/// The text djot.js reads from a reference: note labels kept (`notes`) or dropped,
/// a line break as a newline, a quote pair dropped, smart punctuation as written.
#[derive(Clone, Copy)]
enum NoteText {
    All,
    EscapedBracket,
}

fn plain_text(node: &[Spanned<'_>], input: &str, notes: NoteText) -> String {
    let inner = node
        .get(1..node.len().saturating_sub(1))
        .unwrap_or_default();
    let paired = paired_quotes(inner);
    let mut text = String::new();
    for (index, (event, span)) in inner.iter().enumerate() {
        match event {
            Event::Str(s) => text.push_str(s),
            Event::FootnoteReference(label, _)
                if matches!(notes, NoteText::All)
                    || (matches!(notes, NoteText::EscapedBracket)
                        && (label.contains("\\[") || label.contains("\\]"))) =>
            {
                text.push_str(label);
            }
            Event::Softbreak | Event::Hardbreak => text.push('\n'),
            Event::Ellipsis
            | Event::EnDash
            | Event::EmDash
            | Event::LeftSingleQuote
            | Event::RightSingleQuote
            | Event::LeftDoubleQuote
            | Event::RightDoubleQuote
                if !paired.contains(&index) =>
            {
                text.push_str(input.get(span.clone()).unwrap_or_default());
            }
            _ => {}
        }
    }
    text
}

/// The indices of quote marks that pair up; djot.js reads a pair as a container with no text of its own.
fn paired_quotes(events: &[Spanned<'_>]) -> Vec<usize> {
    let mut paired = Vec::new();
    let (mut single, mut double) = (Vec::new(), Vec::new());
    for (index, (event, _)) in events.iter().enumerate() {
        match event {
            Event::LeftSingleQuote => single.push(index),
            Event::LeftDoubleQuote => double.push(index),
            Event::RightSingleQuote => {
                if let Some(open) = single.pop() {
                    paired.extend([open, index]);
                }
            }
            Event::RightDoubleQuote => {
                if let Some(open) = double.pop() {
                    paired.extend([open, index]);
                }
            }
            _ => {}
        }
    }
    paired
}

/// `[label` then the written suffix as text; an image becomes `![alt` and the suffix.
fn write_suffix(
    events: &mut Vec<Spanned<'_>>,
    input: &str,
    node: Range<usize>,
    image: bool,
    suffix: &str,
) {
    let (Some((_, open_span)), Some((_, close_span))) =
        (events.get(node.start), events.get(node.end))
    else {
        return;
    };
    let (open_span, close_span) = (open_span.clone(), close_span.clone());
    if image {
        // A note call in image alt contributes its authored label text.
        let alt = events
            .get(node.start..=node.end)
            .map(|n| plain_text(n, input, NoteText::EscapedBracket))
            .unwrap_or_default();
        let text = format!("![{alt}{suffix}");
        events.splice(
            node.start..=node.end,
            [(Event::Str(text.into()), open_span.start..close_span.end)],
        );
        return;
    }
    if let Some(open) = events.get_mut(node.start) {
        *open = (Event::Str("[".into()), open_span);
    }
    if let Some(close) = events.get_mut(node.end) {
        *close = (Event::Str(suffix.to_string().into()), close_span);
    }
}
