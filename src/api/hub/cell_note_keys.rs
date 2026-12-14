//! GFM reads `\|` in a table cell as `|` before the cell's inlines, so a note
//! call there misses a definition that spells the pipe otherwise, and comrak
//! rejects a label with a space (carve#7255, carve-rs#5976). Each definition such a
//! call matches, and every call of it, takes one ASCII placeholder; the finished
//! tree swaps it for the label (carve-js `gfm-table-labels.ts`).

use crate::api::gfm::label_key;
use crate::import::value::Value;
use comrak::nodes::{AstNode, NodeValue};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static CELL_NOTE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\n]*\\\|[^\]\n]*)\]").ok());
static ANY_NOTE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[\^[^\]\n]+\]").ok());

type Range = (usize, usize);

/// What one placeholder stands for.
#[derive(Debug, Clone)]
struct Placeholder {
    /// The label as its first definition writes it.
    authored: String,
    /// The label of the imported note.
    label: String,
}

/// How a node writes a placeholder that it holds.
#[derive(Clone, Copy)]
enum Kind {
    Note,
    Text,
    Other,
}

/// The placeholders of one import, in the order the cells call them: the key of
/// the first one is `{prefix}0x`.
#[derive(Debug, Clone, Default)]
pub(super) struct Placeholders {
    prefix: String,
    held: Vec<Placeholder>,
}

impl Placeholders {
    /// The authored spelling of `text`, when it holds a placeholder.
    pub(super) fn authored(&self, text: &str) -> Option<String> {
        self.replaced(text, |held| held.authored.clone())
    }

    /// The imported label of the note key `text`, when it is a placeholder.
    pub(super) fn label(&self, text: &str) -> Option<String> {
        self.replaced(text, |held| held.label.clone())
    }

    /// Gives each note and call its label. A placeholder that comrak read as
    /// something else goes back to the text the author wrote.
    pub(super) fn restore(&self, children: &mut [Value]) {
        if self.held.is_empty() {
            return;
        }
        let mut pending: Vec<&mut Value> = children.iter_mut().collect();
        while let Some(node) = pending.pop() {
            let kind = match node["type"].as_str() {
                Some("footnote" | "footnote_ref") => Kind::Note,
                Some("text") => Kind::Text,
                _ => Kind::Other,
            };
            match node {
                Value::String(text) => {
                    if let Some(back) = self.authored(text) {
                        *node = back.into();
                    }
                }
                Value::Array(items) => pending.extend(items.iter_mut()),
                Value::Object(map) => {
                    for (name, value) in map.iter_mut() {
                        if let Some(text) = value.as_str() {
                            if let Some(back) = self.slot(kind, name, text) {
                                *value = back.into();
                            }
                        } else if value.is_array() || value.is_object() {
                            pending.push(value);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn slot(&self, kind: Kind, name: &str, text: &str) -> Option<String> {
        match (kind, name) {
            (Kind::Note, "key") => self.label(text),
            (Kind::Text, _) => self.replaced(text, |held| held.authored.replace("\\|", "|")),
            _ => self.authored(text),
        }
    }

    fn replaced(&self, text: &str, back: impl Fn(&Placeholder) -> String) -> Option<String> {
        if self.held.is_empty() || !text.contains(&self.prefix) {
            return None;
        }
        let mut out = String::with_capacity(text.len());
        let mut parts = text.split(&self.prefix);
        out.push_str(parts.next()?);
        for part in parts {
            let found = part.split_once('x').and_then(|(number, rest)| {
                Some((self.held.get(number.parse::<usize>().ok()?)?, rest))
            });
            if let Some((held, rest)) = found {
                out.push_str(&back(held));
                out.push_str(rest);
            } else {
                out.push_str(&self.prefix);
                out.push_str(part);
            }
        }
        Some(out)
    }
}

fn line_starts(input: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

fn offset(starts: &[usize], line: usize, column: usize) -> Option<usize> {
    Some(starts.get(line.checked_sub(1)?)? + column.checked_sub(1)?)
}

fn escaped(text: &str, at: usize) -> bool {
    super::reread::backslashes_before(text.as_bytes(), at) % 2 == 1
}

/// The byte ranges of the parts of `text` that look like a destination (carve-js
/// `linkDestinationSpans`).
fn destination_spans(text: &str) -> Vec<Range> {
    let bytes = text.as_bytes();
    let (mut open, mut spans) = (Vec::new(), Vec::new());
    for (at, paren) in text.match_indices(['(', ')']) {
        if escaped(text, at) {
            continue;
        }
        if paren == "(" {
            open.push(at);
        } else if let Some(start) = open.pop()
            && let Some(close) = start.checked_sub(1)
            && bytes.get(close) == Some(&b']')
            && !escaped(text, close)
        {
            // A destination inside this one closed first.
            while spans.last().is_some_and(|&(inner, _)| inner > start) {
                spans.pop();
            }
            spans.push((start, at + 1));
        }
    }
    spans
}

/// The byte ranges of the code spans of `text` (carve-js `codeSpans`).
fn code_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes.get(at) != Some(&b'`') || escaped(text, at) {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while bytes.get(end) == Some(&b'`') {
            end += 1;
        }
        let run = end - at;
        let fence = text.get(at..end).unwrap_or_default();
        let mut from = end;
        let close = loop {
            let Some(found) = text.get(from..).and_then(|t| t.find(fence)) else {
                break None;
            };
            let close = from + found;
            let before = close.checked_sub(1).and_then(|b| bytes.get(b));
            if before == Some(&b'`') || bytes.get(close + run) == Some(&b'`') {
                from = close + run;
                continue;
            }
            break Some(close);
        };
        match close {
            Some(close) => {
                spans.push((at, close + run));
                at = close + run;
            }
            None => at = end,
        }
    }
    spans
}

/// The parts of a first read that say where a definition or a call can stand.
#[derive(Default)]
struct Layout {
    definitions: Vec<Range>,
    cells: Vec<Range>,
    /// Code and raw HTML blocks.
    blocks: Vec<Range>,
    /// Code spans and tags.
    spans: Vec<Range>,
    destinations: Vec<Range>,
}

impl Layout {
    fn read(input: &str, options: &comrak::Options<'_>) -> Self {
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(&arena, input, options);
        let starts = line_starts(input);
        let mut found = Self::default();
        for node in root.descendants() {
            let Some(range) = byte_range(node, &starts, input.len()) else {
                continue;
            };
            match node.data.borrow().value {
                NodeValue::TableCell => found.cells.push(range),
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) => found.blocks.push(range),
                NodeValue::Code(_) | NodeValue::HtmlInline(_) => found.spans.push(range),
                NodeValue::Link(_) | NodeValue::Image(_) => {
                    let text_end = node
                        .last_child()
                        .and_then(|child| byte_range(child, &starts, input.len()))
                        .map_or(range.0, |(_, end)| end);
                    found
                        .destinations
                        .extend(destination(input, range, text_end));
                }
                _ => {}
            }
        }
        // An image comes before the links of its text, which end first.
        found.destinations.sort_unstable();
        found.definitions = super::notes::authored_definition_labels(input, root);
        found
            .definitions
            .retain(|&(start, _)| !inside(&found.spans, start));
        found
    }
}

/// Where the link or image at `range` spells its destination; a reference has none.
fn destination(input: &str, (start, end): Range, text_end: usize) -> Option<Range> {
    if input.get(start..end)?.starts_with('<') {
        return Some((start, end));
    }
    let open = text_end + input.get(text_end..end)?.find("](")?;
    Some((open, end))
}

fn byte_range<'a>(node: &'a AstNode<'a>, starts: &[usize], len: usize) -> Option<Range> {
    let pos = node.data.borrow().sourcepos;
    let start = offset(starts, pos.start.line, pos.start.column)?;
    let end = (offset(starts, pos.end.line, pos.end.column)? + 1).min(len);
    (start < end).then_some((start, end))
}

/// Whether one of the sorted `ranges` holds `at`.
fn inside(ranges: &[Range], at: usize) -> bool {
    ranges
        .get(..ranges.partition_point(|&(start, _)| start <= at))
        .and_then(<[Range]>::last)
        .is_some_and(|&(_, end)| at < end)
}

/// The definitions of a document and the placeholders its cell calls give them.
struct Labels<'s> {
    input: &'s str,
    definitions: Vec<Range>,
    /// The first definition of each folded label; a label an import takes is added.
    first: HashMap<String, usize>,
    /// The placeholder of each folded definition label.
    keys: HashMap<String, String>,
    placeholders: Placeholders,
    /// What stands for `\]` in the input.
    bracket: Option<char>,
}

impl<'s> Labels<'s> {
    fn new(input: &'s str, definitions: Vec<Range>, bracket: Option<char>) -> Self {
        let mut first = HashMap::new();
        for (index, &(start, end)) in definitions.iter().enumerate() {
            first
                .entry(label_key(input.get(start..end).unwrap_or_default()))
                .or_insert(index);
        }
        Self {
            input,
            definitions,
            first,
            keys: HashMap::new(),
            placeholders: Placeholders {
                prefix: unused_prefix(input),
                held: Vec::new(),
            },
            bracket,
        }
    }

    /// The placeholder for the call `raw` of a cell, when a definition matches it.
    fn call(&mut self, raw: &str) -> Option<String> {
        let &index = self
            .first
            .get(&label_key(&raw.replace("\\|", "|")))
            .or_else(|| self.first.get(&label_key(raw)))?;
        let &(start, end) = self.definitions.get(index)?;
        let authored = self.input.get(start..end)?;
        let folded = label_key(authored);
        if let Some(key) = self.keys.get(&folded) {
            return Some(key.clone());
        }
        let key = format!(
            "{}{}x",
            self.placeholders.prefix,
            self.placeholders.held.len()
        );
        let authored = self
            .bracket
            .map_or_else(|| authored.to_owned(), |key| authored.replace(key, "\\]"));
        let label = self.free_label(&authored);
        self.first.entry(label_key(&label)).or_insert(index);
        self.keys.insert(folded, key.clone());
        self.placeholders.held.push(Placeholder { authored, label });
        Some(key)
    }

    /// A bare pipe would split the cell, so the label is percent-encoded, escaped
    /// when another note has that label, and numbered when both are taken.
    fn free_label(&self, authored: &str) -> String {
        if authored.contains("\\|") {
            return authored.to_owned();
        }
        let encoded = uri_component(authored);
        let free = |label: &String| !self.first.contains_key(&label_key(label));
        [encoded.clone(), authored.replace('|', "\\|")]
            .into_iter()
            .find(free)
            .or_else(|| {
                (2..=self.first.len() + 2)
                    .map(|n| format!("{encoded}-{n}"))
                    .find(free)
            })
            .unwrap_or(encoded)
    }
}

fn unused_prefix(input: &str) -> String {
    let mut prefix = "carvepipe".to_owned();
    while input.contains(&prefix) {
        prefix.push('q');
    }
    prefix
}

/// JavaScript's `encodeURIComponent`.
fn uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            super::destinations::percent_encode(&mut out, ch);
        }
    }
    out
}

/// The input with a placeholder for each label that an escaped-pipe cell call names.
pub(super) fn rewrite(
    input: &str,
    options: &comrak::Options<'_>,
    bracket: Option<char>,
) -> Option<(String, Placeholders)> {
    if !options.extension.footnotes || !input.contains("[^") || !input.contains("\\|") {
        return None;
    }
    let pattern = CELL_NOTE.as_ref()?;
    if !pattern.is_match(input) {
        return None;
    }
    let mut layout = Layout::read(input, options);
    let definitions = std::mem::take(&mut layout.definitions);
    let mut labels = Labels::new(input, definitions, bracket);
    let mut edits = Vec::new();
    for &(start, end) in &layout.cells {
        let content = input.get(start..end).unwrap_or_default();
        let spans = code_spans(content);
        for raw in pattern.captures_iter(content).filter_map(|c| c.get(1)) {
            if !inside(&spans, raw.start())
                && !escaped(content, raw.start() - "[^".len())
                && let Some(key) = labels.call(raw.as_str())
            {
                edits.push(((start + raw.start(), start + raw.end()), key));
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    definition_edits(&labels, &mut edits);
    outside_calls(&labels, &layout, &mut edits);
    edits.sort_unstable();
    Some((edited(input, &edits), labels.placeholders))
}

/// A repeated definition takes the placeholder too, so it stays a repeat.
fn definition_edits(labels: &Labels<'_>, edits: &mut Vec<(Range, String)>) {
    for &(start, end) in &labels.definitions {
        let folded = label_key(labels.input.get(start..end).unwrap_or_default());
        if let Some(key) = labels.keys.get(&folded) {
            edits.push(((start, end), key.clone()));
        }
    }
}

fn outside_calls(labels: &Labels<'_>, layout: &Layout, edits: &mut Vec<(Range, String)>) {
    let Some(pattern) = ANY_NOTE.as_ref() else {
        return;
    };
    let input = labels.input;
    let text_only = [
        &layout.cells,
        &layout.blocks,
        &layout.spans,
        &layout.destinations,
    ];
    // A placeholder for a label with a space would make such a part a destination.
    let spaced = if labels.keys.keys().any(|key| key.contains(' ')) {
        destination_spans(input)
    } else {
        Vec::new()
    };
    let definitions: HashSet<Range> = labels.definitions.iter().copied().collect();
    for call in pattern.find_iter(input) {
        let opener = call.start();
        let range = (opener + "[^".len(), call.end() - "]".len());
        let raw = input.get(range.0..range.1).unwrap_or_default();
        let Some(key) = labels.keys.get(&label_key(raw)) else {
            continue;
        };
        let held = definitions.contains(&range)
            || text_only.iter().any(|ranges| inside(ranges, opener))
            || raw.contains([' ', '\t']) && inside(&spaced, opener);
        if !held && !escaped(input, opener) {
            edits.push((range, key.clone()));
        }
    }
}

/// `input` with each of the sorted `edits` in place of its range.
fn edited(input: &str, edits: &[(Range, String)]) -> String {
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    for ((start, end), text) in edits {
        if *start < from {
            continue;
        }
        out.push_str(input.get(from..*start).unwrap_or_default());
        out.push_str(text);
        from = *end;
    }
    out.push_str(input.get(from..).unwrap_or_default());
    out
}
