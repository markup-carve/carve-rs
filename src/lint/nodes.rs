//! Checks tied to parsed nodes and their source positions (C2-W-107).

use super::walk::{PathNode, path_text};
use super::{LintOptions, active, drop_replaced};
use super::{braced, data_model};
use crate::diagnostic::Diagnostic;
use crate::source::Source;
use crate::view::V;
use std::cell::OnceCell;
use std::collections::HashSet;

fn field<'a>(value: V<'a>, path: &str) -> V<'a> {
    value.field(path)
}

pub(super) type Item<'a> = ScopedItem<'a, 'a>;

pub(super) struct ScopedItem<'t, 'a> {
    pub(super) node: V<'t>,
    /// The node's start and end offsets.
    pub(super) bounds: Option<(usize, usize)>,
    pub(super) path: OnceCell<String>,
    pub(super) path_node: Option<&'a PathNode<'a>>,
    pub(super) parents: Option<&'a Parent<'a>>,
}

impl ScopedItem<'_, '_> {
    fn path(&self) -> &str {
        self.path.get_or_init(|| path_text(self.path_node))
    }
}

pub(super) struct Parent<'a> {
    pub(super) kind: &'a str,
    /// The key of a footnote definition.
    pub(super) key: Option<&'a str>,
    pub(super) depth: usize,
    pub(super) previous: Option<&'a Parent<'a>>,
}

fn parent_nodes<'i, 'a>(item: &'i Item<'a>) -> impl Iterator<Item = &'i Parent<'a>> {
    std::iter::successors(item.parents, |parent| parent.previous)
}

fn parent_kinds<'a>(item: &Item<'a>) -> impl Iterator<Item = &'a str> {
    parent_nodes(item).map(|parent| parent.kind)
}

struct Sink<'a> {
    source: &'a str,
    positions: Source<'a>,
    options: &'a LintOptions,
    output: &'a mut Vec<Diagnostic>,
    replacing: Vec<usize>,
    /// The footnote keys a `footnote_ref` names.
    references: &'a HashSet<&'a str>,
    /// The bare URLs of the source, sorted, read once by the platform rules (C2-W-109).
    bare_urls: OnceCell<Vec<(usize, usize)>>,
}

impl Sink<'_> {
    fn emit(
        &mut self,
        code: &'static str,
        item: &Item<'_>,
        values: &[(&str, &str)],
        message: usize,
    ) {
        let Some((from, to)) = item.bounds else {
            return;
        };
        self.emit_range(code, from, to, item.path(), values, message);
    }

    fn emit_range(
        &mut self,
        code: &'static str,
        from: usize,
        to: usize,
        path: &str,
        values: &[(&str, &str)],
        message: usize,
    ) {
        if !active(code, self.options) {
            return;
        }
        let pos = self.positions.pos(from, to);
        self.replacing.push(self.output.len());
        let mut finding = Diagnostic::nth(code, message, values, None, Some(pos));
        finding.path = Some(path.to_string());
        self.output.push(finding);
    }

    fn bare_urls(&self) -> &[(usize, usize)] {
        self.bare_urls.get_or_init(|| bare_urls(self.source))
    }
}

fn bounds(node: V<'_>) -> Option<(usize, usize)> {
    node.offsets()
}

pub(super) fn scan(
    source: &str,
    options: &LintOptions,
    base_items: Vec<Item<'_>>,
    references: &HashSet<&str>,
    output: &mut Vec<Diagnostic>,
) {
    if base_items.is_empty() {
        return;
    }
    scan_tree(source, options, base_items, references, output);
}

/// The active rules absent from the data catalog need only these node kinds and source marks.
/// All other node rules are supplied by the interpreter. A kind not named here stays on the
/// hand scanner, so adding a new node kind cannot silently bypass a hand-written rule.
pub(super) fn needs_hand_node(kind: &str, raw: &str) -> bool {
    match kind {
        "text" => !raw.is_ascii() || raw.bytes().any(|byte| matches!(byte, b'{' | b'#' | b'@')),
        "code" => !raw.is_ascii() || raw.bytes().any(|byte| matches!(byte, b'#' | b'@')),
        "math" | "code_block" => !raw.is_ascii(),
        "strike" => raw.contains("~>"),
        "link" => {
            // Both hand-only link labels, "here" and "read more", contain an r.
            // A comment or span can contain a closing bracket. Only
            // reject the candidate if the entire range lacks the letter.
            raw.bytes().any(|byte| matches!(byte, b'r' | b'R'))
        }
        _ if braced::LEAVES.contains(&kind) => braced::may_hold_opener(raw),
        "document" | "frontmatter" | "list" | "list_item" | "table" | "table_head"
        | "table_body" | "table_foot" | "table_row" | "table_cell" | "table_column"
        | "soft_break" | "hard_break" | "line_break" | "strong" | "emphasis" => false,
        _ => true,
    }
}

fn scan_tree(
    source: &str,
    options: &LintOptions,
    mut items: Vec<Item<'_>>,
    references: &HashSet<&str>,
    output: &mut Vec<Diagnostic>,
) {
    items.sort_by_cached_key(|item| item.bounds.map_or(0, |(start, _)| start));
    let mut sink = Sink {
        source,
        positions: Source::original_text(source),
        options,
        output,
        replacing: Vec::new(),
        references,
        bare_urls: OnceCell::new(),
    };
    for item in &items {
        check_node(item, &mut sink);
    }
    drop_replaced(sink.output, &sink.replacing);
}

pub(super) fn has_authored_name(node: V<'_>) -> bool {
    node.at("attrs")
        .at("keyValues")
        .as_array()
        .is_some_and(|pairs| {
            pairs.iter().any(|pair| {
                pair.as_array()
                    .and_then(crate::view::Arr::first)
                    .and_then(V::as_str)
                    .is_some_and(|key| {
                        key.eq_ignore_ascii_case("aria-label")
                            || key.eq_ignore_ascii_case("aria-labelledby")
                    })
            })
        })
}

fn check_node(item: &Item<'_>, sink: &mut Sink<'_>) {
    check_block_node(item, sink);
    check_inline_node(item, sink);
}

fn check_block_node(item: &Item<'_>, sink: &mut Sink<'_>) {
    match item.node.ty().as_str().unwrap_or("") {
        "link" => link(item, sink),
        "code" => {
            platform_tokens(item, sink);
            bidi(item, sink);
        }
        "math" | "code_block" => bidi(item, sink),
        "inline_extension" => display_controls(item, sink),
        _ => {}
    }
}

fn check_inline_node(item: &Item<'_>, sink: &mut Sink<'_>) {
    match item.node.ty().as_str().unwrap_or("") {
        "text" => text_node(item, sink),
        kind if braced::LEAVES.contains(&kind) => braced_openers(item, sink),
        "strike" => strike(item, sink),
        "comment" => comment(item, sink),
        "mention" | "tag" => platform_tokens(item, sink),
        _ => {}
    }
}

fn link(item: &Item<'_>, sink: &mut Sink<'_>) {
    let node = item.node;
    if node.get("href").is_none() || link_has_image(node) {
        return;
    }
    let folded = fold_link_text(&data_model::plain_children(node));
    if ["click here", "here", "read more"].contains(&folded.as_str())
        && !has_descriptive_aria_label(node)
    {
        sink.emit("non-descriptive-link-text", item, &[], 0);
    }
}

fn fold_link_text(text: &str) -> String {
    text.split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn has_descriptive_aria_label(node: V<'_>) -> bool {
    field(node, "/attrs/keyValues")
        .as_array()
        .is_some_and(|pairs| {
            pairs.iter().any(|pair| {
                pair.item(0)
                    .as_str()
                    .is_some_and(|key| key.eq_ignore_ascii_case("aria-label"))
                    && pair.item(1).as_str().is_some_and(|value| {
                        let folded = fold_link_text(value);
                        !folded.is_empty()
                            && !["click here", "here", "read more"].contains(&folded.as_str())
                    })
            })
        })
}

fn link_has_image(node: V<'_>) -> bool {
    let mut pending = Vec::new();
    if let Some(children) = data_model::label_children(node) {
        pending.extend(children.iter());
    }
    while let Some(child) = pending.pop() {
        if child.ty().as_str() == Some("image") {
            return true;
        }
        if let Some(children) = data_model::label_children(child) {
            pending.extend(children.iter());
        }
    }
    false
}

fn text_node(item: &Item<'_>, sink: &mut Sink<'_>) {
    platform_tokens(item, sink);
    bidi(item, sink);
}

/// C2-W-109: the platform rules read the source a host scans, so a token's boundaries and a bare URL
/// around it are read there, across the edges of the nodes the parse split it into.
fn platform_tokens(item: &Item<'_>, sink: &mut Sink<'_>) {
    if !sink.options.platforms.contains(&super::Platform::Github)
        || unreferenced_footnote(item, sink)
    {
        return;
    }
    let Some((from, to)) = item.bounds else {
        return;
    };
    let source = sink.source;
    let Some(text) = source.get(from..to) else {
        return;
    };
    let masked = if item.node.ty() == "code" {
        code_destinations(text, from)
    } else {
        Vec::new()
    };
    let path = item.path().to_owned();
    for (sigil, code) in [
        (b'#', "platform-issue-reference"),
        (b'@', "platform-mention-token"),
    ] {
        let mut found = text.bytes().position(|b| b == sigil);
        while let Some(offset) = found {
            let at = from + offset;
            let end = token_end(source.as_bytes(), at, sigil);
            let next = match end {
                Some(end) if !within(sink.bare_urls(), at) && !within(&masked, at) => {
                    let token = source.get(at..end).unwrap_or("");
                    sink.emit_range(
                        code,
                        at,
                        end,
                        &path,
                        &[("host", "GitHub"), ("text", token)],
                        0,
                    );
                    end - from
                }
                _ => offset + 1,
            };
            found = text
                .as_bytes()
                .get(next..)
                .and_then(|rest| rest.iter().position(|&b| b == sigil))
                .map(|n| next + n);
        }
    }
}

const fn is_ascii_word(byte: Option<&u8>) -> bool {
    matches!(byte, Some(b) if b.is_ascii_alphanumeric() || *b == b'_')
}

/// The end of the token whose sigil stands at `at`, or `None` where its left boundary or its shape
/// rules it out.
fn token_end(source: &[u8], at: usize, sigil: u8) -> Option<usize> {
    let before = at.checked_sub(1).and_then(|n| source.get(n));
    if is_ascii_word(before) || before.is_some_and(|b| *b == b'/' || *b == sigil) {
        return None;
    }
    let mut end = at + 1;
    if sigil == b'#' {
        while source.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let after = source.get(end);
        return (end > at + 1
            && !is_ascii_word(after)
            && !matches!(after, Some(b'-' | b'#' | b'/')))
        .then_some(end);
    }
    if matches!(before, Some(b'.' | b'-')) || !is_ascii_word(source.get(end)) {
        return None;
    }
    loop {
        while is_ascii_word(source.get(end)) || source.get(end) == Some(&b'-') {
            end += 1;
        }
        if source.get(end) != Some(&b'.') || !is_ascii_word(source.get(end + 1)) {
            return Some(end);
        }
        end += 1;
    }
}

/// Whether `at` lies in one of the sorted, disjoint `spans`.
fn within(spans: &[(usize, usize)], at: usize) -> bool {
    let low = spans.partition_point(|&(_, end)| end <= at);
    spans.get(low).is_some_and(|&(start, _)| start <= at)
}

/// A balanced `](...)` run inside a code span reads as a destination to a host, as 0.1 masked it.
fn code_destinations(text: &str, offset: usize) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let Some(first) = text.find('[') else {
        return out;
    };
    let mut closes = std::collections::HashMap::new();
    let mut open = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'(' => open.push(at),
            b')' => {
                if let Some(start) = open.pop() {
                    closes.insert(start, at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    let mut from = first + 1;
    while let Some(n) = text.get(from..).and_then(|rest| rest.find("](")) {
        let at = from + n;
        from = at + 1;
        let Some(&close) = closes.get(&(at + 1)) else {
            continue;
        };
        if at.checked_sub(1).and_then(|n| bytes.get(n)) == Some(&b'\\') {
            continue;
        }
        out.push((offset + at + 2, offset + close));
        from = close + 1;
    }
    out
}

/// The bare URLs of a source: a scheme, `://` and the rest up to white space (C2-W-109).
fn bare_urls(source: &str) -> Vec<(usize, usize)> {
    static BARE_URL: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?-u:\b)[a-zA-Z][a-zA-Z0-9+.-]*://\S+").ok()
    });
    let Some(pattern) = BARE_URL.as_ref().filter(|_| source.contains("://")) else {
        return Vec::new();
    };
    pattern
        .find_iter(source)
        .map(|found| (found.start(), found.end()))
        .collect()
}

/// The block position can extend through a caption. Each line in the parsed
/// value accounts for one source line, regardless of prefixes or CRLF.
fn bidi_bounds(item: &Item<'_>, source: &str) -> Option<(usize, usize)> {
    let (from, to) = item.bounds?;
    if item.node.ty() == "code" {
        let raw = source.get(from..to)?;
        if raw.starts_with('`') {
            return Some((from, from + crate::inline::code_span(raw, 0).end));
        }
    }
    let V::Node(crate::ast::Node::CodeBlock(block)) = item.node else {
        return Some((from, to));
    };
    let quotes = parent_kinds(item)
        .filter(|kind| *kind == "block_quote")
        .count();
    let opener = data_model::opener_start(source, from, quotes);
    let start = opener + source.get(opener..to)?.find('\n')? + 1;
    let lines = block.value.lines().count();
    let len = source
        .get(start..to)?
        .split_inclusive('\n')
        .take(lines)
        .map(str::len)
        .sum::<usize>();
    Some((start, start + len))
}

fn bidi(item: &Item<'_>, sink: &mut Sink<'_>) {
    if parent_kinds(item).any(|kind| kind == "code_block") && item.path().contains("/title/") {
        return;
    }
    let Some((from, to)) = bidi_bounds(item, sink.source) else {
        return;
    };
    let raw = sink.source.get(from..to).unwrap_or("");
    for (at, ch) in bidi_controls(raw) {
        let code = format!("{:04X}", ch as u32);
        sink.emit_range(
            "bidi-control-in-source",
            from + at,
            from + at + ch.len_utf8(),
            item.path(),
            &[("code", &code)],
            0,
        );
    }
}

/// A flattened display (C2-X-057) has no child position. Match its
/// controls from the end of the label so a hidden target cannot supply
/// a second finding, even when both contain the same control.
fn display_controls(item: &Item<'_>, sink: &mut Sink<'_>) {
    use crate::ast::Node;
    let V::Node(Node::InlineExtension(ext)) = item.node else {
        return;
    };
    if ext.name != "carve.wiki" {
        return;
    }
    let Some([Node::Text(text)]) = ext.fallback.as_deref() else {
        return;
    };
    if text.pos.is_some() || text.value.is_ascii() {
        return;
    }
    let Some((from, to)) = item.bounds else {
        return;
    };
    let Some((raw, _)) = sink.source.get(from..to).and_then(|s| s.rsplit_once(']')) else {
        return;
    };
    // Without a separator the source contains only target metadata.
    let Some((target, display)) = raw.split_once('|') else {
        return;
    };
    let from = from + target.len() + 1;
    let mut before = display.len();
    for (_, ch) in bidi_controls(text.value).rev() {
        let Some(at) = display[..before].rfind(ch) else {
            break;
        };
        before = at;
        let code = format!("{:04X}", ch as u32);
        sink.emit_range(
            "bidi-control-in-source",
            from + at,
            from + at + ch.len_utf8(),
            &format!("{}/fallback/0", item.path()),
            &[("code", &code)],
            0,
        );
    }
}

fn bidi_controls(raw: &str) -> impl DoubleEndedIterator<Item = (usize, char)> {
    raw.char_indices()
        .filter(|&(_, ch)| matches!(ch as u32, 0x202a..=0x202e | 0x2066..=0x2069))
}

/// C2-N-086: a code include is a literal payload, even where it looks
/// like markup, a lint control or an extension target.
pub(super) fn code_payload(raw: &str, options: &LintOptions) -> Vec<Diagnostic> {
    const RULE: &str = "bidi-control-in-source";
    if !active(RULE, options) || raw.is_ascii() {
        return Vec::new();
    }
    let source = Source::original_text(raw);
    bidi_controls(raw)
        .map(|(at, ch)| {
            let code = format!("{:04X}", ch as u32);
            let pos = source.pos(at, at + ch.len_utf8());
            Diagnostic::nth(RULE, 0, &[("code", &code)], None, Some(pos))
        })
        .collect()
}

fn braced_openers(item: &Item<'_>, sink: &mut Sink<'_>) {
    for (at, path) in braced::openers(sink.source, item.node, item.path()) {
        sink.emit_range("braced-span-opener-as-text", at, at + 2, &path, &[], 0);
    }
}

/// A platform token in a footnote nothing references is not published, so it is not reported.
fn unreferenced_footnote(item: &Item<'_>, sink: &Sink<'_>) -> bool {
    parent_nodes(item)
        .filter(|parent| parent.kind == "footnote")
        .last()
        .is_some_and(|footnote| {
            !footnote
                .key
                .is_some_and(|key| sink.references.contains(key))
        })
}

fn strike(item: &Item<'_>, sink: &mut Sink<'_>) {
    if item.node.at("children").as_array().is_some_and(|children| {
        children.iter().any(|child| {
            child.ty() == "text"
                && bounds(child)
                    .and_then(|(from, to)| sink.source.get(from..to))
                    .is_some_and(|raw| {
                        raw.match_indices("~>")
                            .any(|(at, _)| !escaped(raw.as_bytes(), at))
                    })
        })
    }) {
        sink.emit("deprecated-substitution-arrow", item, &[], 0);
    }
}

fn comment(item: &Item<'_>, sink: &mut Sink<'_>) {
    if item.node.at("form") == "line" {
        let Some((from, to)) = item.bounds else {
            return;
        };
        let prefix = sink.source.get(..from).unwrap_or("");
        let line_start = prefix.rfind('\n').map_or(0, |at| at + 1);
        let before = prefix.get(line_start..).unwrap_or("");
        let rest = sink.source.get(from..).unwrap_or("");
        let rest = rest
            .get(..rest.find('\n').unwrap_or(rest.len()))
            .unwrap_or("");
        // C2-I-077: report only when a comment takes a real label's closer.
        if reference_label_open_before_comment(before)
            && rest
                .match_indices(']')
                .any(|(at, _)| !escaped(rest.as_bytes(), at))
        {
            sink.emit_range("comment-in-reference-label", from, to, item.path(), &[], 0);
        }
    }
}

/// C2-I-010, C2-I-072, C2-I-087, C2-I-089: check bracket syntax, not just
/// neighboring bytes. In an inline footnote, `[^` is an ordinary bracket.
fn reference_label_open_before_comment(before: &str) -> bool {
    let bytes = before.as_bytes();
    let mut stack: Vec<(bool, bool)> = Vec::new(); // (inline footnote, label candidate)
    let mut note_depth = 0usize;
    let mut last_closer = None;
    for (at, &byte) in bytes.iter().enumerate() {
        if (byte != b'[' && byte != b']') || escaped(bytes, at) {
            continue;
        }
        // C2-I-076: a label takes its source whole up to its next closer.
        // Brackets inside it do not start another bracket pair.
        if stack.last().is_some_and(|(_, candidate)| *candidate) && byte == b'[' {
            continue;
        }
        if byte == b']' {
            if let Some((note, candidate)) = stack.pop() {
                note_depth -= usize::from(note);
                last_closer = (!note && !candidate).then_some(at);
            }
            continue;
        }
        let in_note = note_depth != 0;
        let note = starts_inline_note(bytes, at, in_note);
        stack.push((
            note,
            starts_reference_label(bytes, at, in_note, note, last_closer),
        ));
        note_depth += usize::from(note);
    }
    stack.last().is_some_and(|(_, candidate)| *candidate)
}

fn starts_inline_note(bytes: &[u8], at: usize, in_note: bool) -> bool {
    !in_note
        && at
            .checked_sub(1)
            .is_some_and(|prev| bytes.get(prev) == Some(&b'^') && !escaped(bytes, prev))
}

fn starts_reference_label(
    bytes: &[u8],
    at: usize,
    in_note: bool,
    note: bool,
    last_closer: Option<usize>,
) -> bool {
    !note
        && ((at > 0 && last_closer == Some(at - 1))
            || (!in_note && bytes.get(at + 1) == Some(&b'^')))
}

fn escaped(text: &[u8], at: usize) -> bool {
    text.get(..at)
        .unwrap_or(&[])
        .iter()
        .rev()
        .take_while(|b| **b == b'\\')
        .count()
        % 2
        == 1
}
