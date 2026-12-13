//! The construct assessments of a GFM import (carve#7059, as 0.1 carve#2792):
//! one record per source construct with its line, fidelity, severity and
//! confidence, next to the loss diagnostics. Port of carve-js
//! `hub-constructs.ts`; the construct names are micromark's token types,
//! mapped here from comrak's nodes.

use super::enclosing::enclosing;
use crate::api::record::{Assessment, Entry};
use crate::api::{DiagnosticCode, RecordCode};
use crate::import::value::Value;
use comrak::nodes::{AstNode, NodeValue};
use std::collections::{HashMap, HashSet};

/// One assessment while the import runs.
pub(crate) struct Assessed {
    kind: &'static str,
    line: usize,
    /// The index of the paragraph assessment around an inline construct.
    parent: Option<usize>,
    /// The destination a link, image, autolink or footnote call reads; `None` when denied.
    url: Option<Option<String>>,
    fidelity: &'static str,
    severity: &'static str,
    confidence: &'static str,
    message: String,
    /// Evidence captured before an image description lost this link.
    synthetic_lost: bool,
}

impl Assessed {
    pub(super) fn read_back(&mut self, back: impl Fn(&str) -> Option<String>) {
        if let Some(Some(url)) = &mut self.url
            && let Some(restored) = back(url)
        {
            *url = restored;
        }
    }
}

/// The comrak line and column of a construct, and how to map them to the input.
pub(super) struct Lines<'s> {
    pub(super) text: &'s str,
    pub(super) starts: Vec<usize>,
    /// Lines before the text that comrak read (a frontmatter block).
    pub(super) base: usize,
    /// The shortest backtick fence a rewritten `$$` math block was given.
    pub(super) math_fence: usize,
}

impl Lines<'_> {
    fn offset(&self, line: usize, column: usize) -> usize {
        self.starts
            .get(line.saturating_sub(1))
            .map_or(self.text.len(), |s| s + column.saturating_sub(1))
    }

    fn source_line(&self, line: usize, _column: usize) -> usize {
        line + self.base
    }
}

/// The carve-js node each micromark token imports as (`MARKDOWN_NODES`).
const NODES: [(&str, &str); 27] = [
    ("atxHeading", "heading"),
    ("setextHeading", "heading"),
    ("blockQuote", "block_quote"),
    ("listOrdered", "list"),
    ("listUnordered", "list"),
    ("codeFenced", "code_block"),
    ("codeIndented", "code_block"),
    ("thematicBreak", "thematic_break"),
    ("htmlFlow", "raw_block"),
    ("table", "table"),
    ("mathFlow", "math"),
    ("mathText", "math"),
    ("gfmFootnoteDefinition", "footnote"),
    ("yaml", "frontmatter"),
    ("toml", "frontmatter"),
    ("strong", "strong"),
    ("emphasis", "emphasis"),
    ("strikethrough", "delete"),
    ("codeText", "code"),
    ("link", "link"),
    ("autolink", "link"),
    ("literalAutolink", "link"),
    ("image", "image"),
    ("hardBreakEscape", "hard_break"),
    ("hardBreakTrailing", "hard_break"),
    ("htmlText", "raw_inline"),
    ("gfmFootnoteCall", "footnote_ref"),
];

/// The HTML elements a node is read from (`NODE_ELEMENTS`).
const ELEMENTS: [(&str, &[&str]); 16] = [
    ("admonition", &["blockquote", "aside"]),
    ("heading", &["h1", "h2", "h3", "h4", "h5", "h6"]),
    ("block_quote", &["blockquote"]),
    ("list", &["ul", "ol", "li", "input"]),
    ("code_block", &["pre"]),
    ("thematic_break", &["hr"]),
    ("table", &["table", "thead", "tbody", "tr", "th", "td"]),
    ("footnote", &["section"]),
    ("strong", &["strong"]),
    ("emphasis", &["em"]),
    ("delete", &["del"]),
    ("code", &["code"]),
    ("link", &["a"]),
    ("image", &["img"]),
    ("hard_break", &["br"]),
    ("footnote_ref", &["a", "sup"]),
];

fn node_of(kind: &str) -> Option<&'static str> {
    NODES
        .iter()
        .find(|(token, _)| *token == kind)
        .map(|&(_, node)| node)
}

fn elements(node: &str) -> &'static [&'static str] {
    ELEMENTS
        .iter()
        .find(|(name, _)| *name == node)
        .map_or(&[], |&(_, found)| found)
}

/// Constructs that keep their node unless a finding names it (`DIRECT_ASSESSMENTS`).
fn direct(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "strong"
            | "emphasis"
            | "strikethrough"
            | "codeText"
            | "link"
            | "autolink"
            | "literalAutolink"
            | "hardBreakEscape"
            | "hardBreakTrailing"
            | "definition"
    )
}

fn code(kind: &str) -> String {
    let mut out = String::from("markdown-");
    for c in kind.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn assessed(kind: &'static str, line: usize) -> Assessed {
    let (fidelity, message) = match kind {
        "paragraph" => (
            "preserved",
            "paragraph assessed during GFM import".to_owned(),
        ),
        "definition" => (
            "normalized",
            "definition assessed during GFM import".to_owned(),
        ),
        "autolink" | "literalAutolink" => {
            ("normalized", format!("{kind} assessed during GFM import"))
        }
        _ => ("preserved", format!("{kind} assessed during GFM import")),
    };
    Assessed {
        kind,
        line,
        parent: None,
        url: None,
        fidelity,
        severity: "info",
        confidence: "exact",
        message,
        synthetic_lost: false,
    }
}

fn denied(url: &str) -> bool {
    static POLICY: std::sync::OnceLock<crate::options::UrlPolicy> = std::sync::OnceLock::new();
    !crate::html::url::allowed(url, POLICY.get_or_init(Default::default))
}

fn checked(url: &str) -> Option<String> {
    (!denied(url)).then(|| url.to_owned())
}

fn code_kind(code: &comrak::nodes::NodeCodeBlock, math_fence: usize) -> &'static str {
    if code.fence_char == b'`' && code.fence_length >= math_fence {
        MATH_BLOCK
    } else if code.fenced {
        "codeFenced"
    } else {
        "codeIndented"
    }
}

/// The micromark token of a comrak block node.
fn block_kind(value: &NodeValue, math_fence: usize) -> Option<&'static str> {
    Some(match value {
        NodeValue::Paragraph => "paragraph",
        NodeValue::Heading(h) if h.setext => "setextHeading",
        NodeValue::Heading(_) => "atxHeading",
        NodeValue::BlockQuote => "blockQuote",
        NodeValue::List(list) if list.list_type == comrak::nodes::ListType::Ordered => {
            "listOrdered"
        }
        NodeValue::List(_) => "listUnordered",
        NodeValue::CodeBlock(code) => code_kind(code, math_fence),
        NodeValue::ThematicBreak(_) => "thematicBreak",
        NodeValue::HtmlBlock(_) => "htmlFlow",
        NodeValue::Table(_) => "table",
        _ => return None,
    })
}

/// The micromark token of a comrak inline node with no destination.
fn inline_kind(value: &NodeValue, text: &[u8], at: usize) -> Option<&'static str> {
    Some(match value {
        NodeValue::Strong(_) => "strong",
        NodeValue::Emph(_) => "emphasis",
        NodeValue::Strikethrough(_) => "strikethrough",
        NodeValue::Code(_) => "codeText",
        NodeValue::HtmlInline(_) => "htmlText",
        NodeValue::Math(_) => "mathText",
        NodeValue::LineBreak if text.get(at) == Some(&b'\\') => "hardBreakEscape",
        NodeValue::LineBreak => "hardBreakTrailing",
        _ => return None,
    })
}

/// A `$$` block the hub rewrote as a fence, which micromark reads as text math in a paragraph.
const MATH_BLOCK: &str = "mathBlock";

/// An escape inside an angle email is text in GFM, even when a later email
/// pass links part of that text. URI autolinks are assessed separately.
fn escaped_angle(text: &str, at: usize, escaped_keys: &[(&str, u8)]) -> bool {
    let Some(tail) = text.get(at..) else {
        return false;
    };
    let span = tail
        .get(..tail.find(['>', '\n']).unwrap_or(tail.len()))
        .unwrap_or(tail);
    let local = span.split('@').next().unwrap_or(span);
    if local.contains(':') {
        return false;
    }
    span.as_bytes().iter().skip(1).any(|&byte| byte == b'\\')
        || escaped_keys.iter().any(|(key, _)| span.contains(key))
}

/// The micromark token a comrak node stands for, and the destination it reads.
fn kind_of(
    value: &NodeValue,
    lines: &Lines<'_>,
    at: usize,
    escaped_keys: &[(&str, u8)],
) -> Option<(&'static str, Option<Option<String>>)> {
    let text = lines.text.as_bytes();
    Some(match value {
        NodeValue::FootnoteDefinition(_) => ("gfmFootnoteDefinition", None),
        NodeValue::FootnoteReference(note) => ("gfmFootnoteCall", Some(Some(note.name.clone()))),
        NodeValue::Image(link) => ("image", Some(checked(&link.url))),
        NodeValue::Link(link) => {
            if text.get(at) == Some(&b'<')
                && link.url.starts_with("mailto:")
                && escaped_angle(lines.text, at, escaped_keys)
            {
                return None;
            }
            let kind = link_kind(text, at);
            (kind, Some(checked(&link.url)))
        }
        _ => (
            block_kind(value, lines.math_fence).or_else(|| inline_kind(value, text, at))?,
            None,
        ),
    })
}

fn link_kind(text: &[u8], at: usize) -> &'static str {
    match text.get(at) {
        Some(b'<') => "autolink",
        Some(b'[') => "link",
        _ => "literalAutolink",
    }
}

struct Found {
    key: (usize, usize),
    id: usize,
    parent: Option<usize>,
    entry: Assessed,
}

fn node_id(node: &AstNode<'_>) -> usize {
    std::ptr::from_ref(node) as usize
}

/// A GFM link token whose destination is lost when its image description is
/// flattened to text for import.
pub(super) struct LostImageLink {
    line: usize,
    column: usize,
    url: String,
    paragraph: Option<usize>,
    note: Option<usize>,
}

pub(super) fn lost_image_link<'a>(node: &'a AstNode<'a>) -> Option<LostImageLink> {
    let url = match &node.data.borrow().value {
        NodeValue::Link(link) => link.url.clone(),
        _ => return None,
    };
    let mut image = false;
    let mut paragraph = None;
    let mut note = None;
    for ancestor in node.ancestors().skip(1) {
        match &ancestor.data.borrow().value {
            NodeValue::Image(_) => image = true,
            NodeValue::Paragraph => paragraph = Some(node_id(ancestor)),
            NodeValue::FootnoteDefinition(_) if note.is_none() => note = Some(node_id(ancestor)),
            _ => {}
        }
    }
    if !image {
        return None;
    }
    let start = node.data.borrow().sourcepos.start;
    Some(LostImageLink {
        line: start.line,
        column: start.column,
        url,
        paragraph,
        note,
    })
}

impl LostImageLink {
    pub(super) fn in_notes(&self, notes: &std::collections::HashSet<usize>) -> bool {
        self.note.is_some_and(|id| notes.contains(&id))
    }
}

struct Boundaries {
    starts: Vec<bool>,
    ends: Vec<bool>,
    quote_depth: Vec<usize>,
}

fn boundaries<'a>(trees: &[&'a AstNode<'a>], lines: &Lines<'_>) -> Boundaries {
    let count = lines.starts.len() + 1;
    let mut starts = vec![false; count];
    let mut ends = vec![false; count];
    let mut quote_delta = vec![0isize; count + 1];
    for node in trees.iter().flat_map(|tree| tree.descendants()) {
        let data = node.data.borrow();
        let start = data.sourcepos.start.line;
        let end = data.sourcepos.end.line;
        if matches!(data.value, NodeValue::BlockQuote) {
            if let Some(slot) = quote_delta.get_mut(start) {
                *slot += 1;
            }
            if let Some(slot) = quote_delta.get_mut(end + 1) {
                *slot -= 1;
            }
        }
        if matches!(
            data.value,
            NodeValue::Item(_)
                | NodeValue::BlockQuote
                | NodeValue::ThematicBreak(_)
                | NodeValue::FootnoteDefinition(_)
        ) && let Some(slot) = starts.get_mut(start)
        {
            *slot = true;
        }
        if (block_kind(&data.value, lines.math_fence).is_some()
            || matches!(
                data.value,
                NodeValue::Item(_) | NodeValue::FootnoteDefinition(_)
            ))
            && let Some(slot) = ends.get_mut(end)
        {
            *slot = true;
        }
    }
    let mut depth = 0isize;
    let quote_depth = quote_delta
        .into_iter()
        .map(|delta| {
            depth += delta;
            usize::try_from(depth).unwrap_or_default()
        })
        .collect();
    Boundaries {
        starts,
        ends,
        quote_depth,
    }
}

/// Micromark starts a setext token at a reference definition immediately before
/// its heading text. Comrak starts the heading at the first text line instead.
fn setext_starts<'a>(
    trees: &[&'a AstNode<'a>],
    lines: &Lines<'_>,
    definitions: &[(usize, usize, String)],
) -> Vec<Option<usize>> {
    if definitions.is_empty() {
        return Vec::new();
    }
    let boundary = boundaries(trees, lines);
    let mut starts = Vec::with_capacity(lines.starts.len());
    let mut definitions = definitions.iter().peekable();
    let mut first = None;
    let mut first_depth = None;
    for (index, &offset) in lines.starts.iter().enumerate() {
        let line = index + 1;
        let end = lines
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(lines.text.len());
        let line_text = lines.text.get(offset..end).unwrap_or_default();
        let container_blank = line_text.chars().all(|ch| ch == '>' || ch.is_whitespace());
        let trimmed = line_text.trim();
        let thematic_opener = trimmed.len() >= 3 && trimmed.bytes().all(|byte| byte == b'-');
        let depth = boundary.quote_depth.get(line).copied().unwrap_or_default();
        if boundary.ends.get(index).copied().unwrap_or_default()
            || boundary.starts.get(line).copied().unwrap_or_default()
            || thematic_opener
            || container_blank
            || first_depth.is_some_and(|previous| previous != depth)
        {
            first = None;
            first_depth = None;
        }
        while definitions.peek().is_some_and(|(at, _, _)| *at < line) {
            definitions.next();
        }
        if let Some((at, _, _)) = definitions.peek()
            && *at == line
        {
            first.get_or_insert(*at);
            first_depth.get_or_insert(depth);
        }
        starts.push(first);
    }
    starts
}

fn setext_text_start(lines: &Lines<'_>, start: usize, end: usize) -> usize {
    (start..end)
        .find(|&line| {
            let begin = lines
                .starts
                .get(line.saturating_sub(1))
                .copied()
                .unwrap_or(0);
            let finish = lines.starts.get(line).copied().unwrap_or(lines.text.len());
            let trimmed = lines.text.get(begin..finish).unwrap_or_default().trim();
            trimmed.len() < 3 || !trimmed.bytes().all(|byte| byte == b'-')
        })
        .unwrap_or(start)
}

fn assessed_line(
    kind: &str,
    start: usize,
    end: usize,
    lines: &Lines<'_>,
    setext_starts: &[Option<usize>],
) -> usize {
    if kind != "setextHeading" {
        return start;
    }
    let text_start = setext_text_start(lines, start, end);
    setext_starts
        .get(text_start.saturating_sub(1))
        .and_then(|line| *line)
        .unwrap_or(text_start)
}

/// The assessments of comrak trees read from one input, in input order. `definitions`
/// holds each reference definition's line, column and decoded destination.
pub(super) fn collect<'a>(
    trees: &[&'a AstNode<'a>],
    lines: &Lines<'_>,
    definitions: &[(usize, usize, String)],
    lost_image_links: &[LostImageLink],
    frontmatter: Option<&'static str>,
    escaped_keys: &[(&str, u8)],
) -> Vec<Assessed> {
    let text = lines.text.as_bytes();
    let mut found: Vec<Found> = Vec::new();
    let setext_starts = setext_starts(trees, lines, definitions);
    let is_paragraph = |n: &'a AstNode<'a>| matches!(n.data.borrow().value, NodeValue::Paragraph);
    let nodes = trees.iter().flat_map(|&tree| enclosing(tree, is_paragraph));
    for (node, paragraph) in nodes {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        let at = lines.offset(pos.start.line, pos.start.column);
        if at >= text.len() {
            continue;
        }
        let Some((kind, url)) = kind_of(&data.value, lines, at, escaped_keys) else {
            continue;
        };
        let key = (pos.start.line, pos.start.column);
        let source_line = assessed_line(kind, pos.start.line, pos.end.line, lines, &setext_starts);
        let line = lines.source_line(source_line, pos.start.column);
        let id = node_id(node);
        if kind == MATH_BLOCK {
            let paragraph = assessed("paragraph", line);
            found.push(Found {
                key,
                id,
                parent: None,
                entry: paragraph,
            });
            let math = assessed("mathText", line);
            found.push(Found {
                key,
                id: 0,
                parent: Some(id),
                entry: math,
            });
            continue;
        }
        let mut entry = assessed(kind, line);
        entry.url = url;
        let parent = if kind == "paragraph" {
            None
        } else {
            paragraph.map(node_id)
        };
        found.push(Found {
            key,
            id,
            parent,
            entry,
        });
    }
    for (line, column, href) in definitions {
        let mut entry = assessed("definition", lines.source_line(*line, *column));
        if denied(href) {
            entry.severity = "warning";
            entry.fidelity = "dropped";
            "Denied URL scheme in reference definition".clone_into(&mut entry.message);
        }
        found.push(Found {
            key: (*line, *column),
            id: 0,
            parent: None,
            entry,
        });
    }
    for link in lost_image_links {
        let at = lines.offset(link.line, link.column);
        let mut entry = assessed(
            link_kind(text, at),
            lines.source_line(link.line, link.column),
        );
        entry.url = Some(checked(&link.url));
        entry.synthetic_lost = true;
        found.push(Found {
            key: (link.line, link.column),
            id: 0,
            parent: link.paragraph,
            entry,
        });
    }
    // comrak moves footnote definitions to the end; micromark reads the input in order.
    if !found.is_sorted_by_key(|f| f.key) {
        found.sort_by_key(|f| f.key);
    }
    let index: HashMap<usize, usize> = found
        .iter()
        .enumerate()
        .filter(|(_, f)| f.entry.kind == "paragraph")
        .map(|(i, f)| (f.id, i))
        .collect();
    let lead = usize::from(frontmatter.is_some());
    let mut out: Vec<Assessed> = frontmatter.map(|f| assessed(f, 1)).into_iter().collect();
    for f in found {
        let mut entry = f.entry;
        entry.parent = f.parent.and_then(|p| index.get(&p)).map(|i| i + lead);
        out.push(entry);
    }
    out
}

const WRITER_LOSSES: [&str; 3] = [
    "writer-refused",
    "structure-unspellable",
    "field-unspellable",
];

fn node_type_at_path<'v>(tree: &'v Value, path: &str) -> Option<&'v str> {
    let mut value = tree;
    let mut kind = None;
    for segment in path.split('/').skip(1) {
        if let Some(t) = value.get("type").and_then(Value::as_str) {
            kind = Some(t);
        }
        let segment = segment.replace("~1", "/").replace("~0", "~");
        let next = match value {
            Value::Array(items) => segment.parse::<usize>().ok().and_then(|i| items.get(i)),
            Value::Object(map) => map.get(&segment),
            _ => None,
        };
        let Some(next) = next else { break };
        value = next;
    }
    if let Some(t) = value.get("type").and_then(Value::as_str) {
        kind = Some(t);
    }
    kind.filter(|&t| t != "document")
}

const fn nested(value: &Value) -> bool {
    matches!(value, Value::Array(_) | Value::Object(_))
}

fn each_node<'v>(tree: &'v Value, mut f: impl FnMut(&'v Value)) {
    let mut pending = vec![tree];
    while let Some(value) = pending.pop() {
        match value {
            Value::Array(items) => pending.extend(items.iter().filter(|v| nested(v))),
            Value::Object(map) => {
                if map.get("type").is_some_and(Value::is_string) {
                    f(value);
                }
                pending.extend(
                    map.iter()
                        .filter(|(k, v)| k.as_str() != "data" && nested(v))
                        .map(|(_, v)| v),
                );
            }
            _ => {}
        }
    }
}

fn group(node: &str) -> &str {
    if node == "block_quote" || node == "div" {
        "admonition-host"
    } else {
        node
    }
}

fn group_count(count: &dyn Fn(&str) -> usize, group: &str) -> usize {
    match group {
        "admonition-host" => count("block_quote") + count("div") + count("admonition"),
        // An angle autolink imports as an `autolink` node, or as a link where its text needs one.
        "link" => count("link") + count("autolink"),
        _ => count(group),
    }
}

/// `count` gives the tree's number of nodes of a type.
fn unverified_nodes(assessed: &[Assessed], count: &dyn Fn(&str) -> usize) -> HashSet<&'static str> {
    if assessed.iter().all(|a| direct(a.kind)) {
        return HashSet::new();
    }
    let mut expected: HashMap<&str, usize> = HashMap::new();
    for node in assessed
        .iter()
        .filter(|a| !a.synthetic_lost)
        .filter_map(|a| node_of(a.kind))
    {
        *expected.entry(group(node)).or_insert(0) += 1;
    }
    let failures: HashSet<&str> = expected
        .into_iter()
        .filter(|&(g, n)| group_count(count, g) != n)
        .map(|(g, _)| g)
        .collect();
    assessed
        .iter()
        .filter(|a| !a.synthetic_lost)
        .filter_map(|a| node_of(a.kind))
        .filter(|node| failures.contains(group(node)))
        .collect()
}

fn decoded(url: &str) -> String {
    crate::api::gfm::percent_decode(url)
}

fn destination_key(node: &str, url: &str) -> (String, String) {
    (node.to_owned(), decoded(url))
}

fn tree_destinations(tree: &Value) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    each_node(tree, |node| {
        let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
        let field = match kind {
            "link" | "autolink" => "href",
            "image" => "src",
            "footnote_ref" => "key",
            _ => return,
        };
        if let Some(url) = node.get(field).and_then(Value::as_str) {
            let node = if kind == "autolink" { "link" } else { kind };
            *counts.entry(destination_key(node, url)).or_insert(0) += 1;
        }
    });
    counts
}

/// The assessments whose own destination the tree still holds as often as the input wrote it.
fn verified_destinations(assessed: &[Assessed], tree: &Value) -> HashSet<usize> {
    let mut expected: HashMap<(String, String), usize> = HashMap::new();
    let keyed: Vec<Option<(String, String)>> = assessed
        .iter()
        .map(|a| match (&a.url, node_of(a.kind)) {
            (Some(Some(url)), Some(node)) => Some(destination_key(node, url)),
            _ => None,
        })
        .collect();
    for key in keyed.iter().flatten() {
        *expected.entry(key.clone()).or_insert(0) += 1;
    }
    let actual = tree_destinations(tree);
    keyed
        .iter()
        .enumerate()
        .filter_map(|(i, key)| {
            let key = key.as_ref()?;
            (actual.get(key).copied().unwrap_or(0) >= expected.get(key).copied().unwrap_or(0))
                .then_some(i)
        })
        .collect()
}

struct Context<'d> {
    flagged: HashSet<&'d str>,
    writer_nodes: HashSet<&'d str>,
    writer_unknown: bool,
    unverified: HashSet<&'static str>,
    verified: HashSet<usize>,
    other_findings: HashSet<&'d str>,
    denied_check: bool,
}

fn context<'d>(
    assessed: &[Assessed],
    diagnostics: &'d [Entry],
    tree: &'d Value,
    count: &dyn Fn(&str) -> usize,
) -> Context<'d> {
    let foreign = |e: &'d Entry| e.foreign_type.as_deref();
    let mut writer_nodes = HashSet::new();
    let mut writer_unknown = false;
    for e in diagnostics
        .iter()
        .filter(|e| WRITER_LOSSES.contains(&e.code.as_str()))
    {
        match e.path.as_deref().and_then(|p| node_type_at_path(tree, p)) {
            Some(t) => {
                writer_nodes.insert(t);
            }
            None => writer_unknown = true,
        }
    }
    let denied_check = diagnostics
        .iter()
        .any(|e| e.code == "import-destination-denied");
    Context {
        flagged: diagnostics.iter().filter_map(foreign).collect(),
        writer_nodes,
        writer_unknown,
        unverified: unverified_nodes(assessed, count),
        verified: if denied_check {
            verified_destinations(assessed, tree)
        } else {
            HashSet::new()
        },
        other_findings: diagnostics
            .iter()
            .filter(|e| e.code != "import-destination-denied")
            .filter_map(foreign)
            .collect(),
        denied_check,
    }
}

fn degrade(entry: &mut Assessed, message: String) {
    entry.severity = "warning";
    entry.fidelity = "degraded";
    entry.confidence = "inferred";
    entry.message = message;
}

fn finish_one(index: usize, entry: &mut Assessed, cx: &Context<'_>) {
    if entry.synthetic_lost {
        degrade(
            entry,
            "link was flattened inside an image description".to_owned(),
        );
        return;
    }
    let node = if entry.kind == "paragraph" {
        Some("paragraph")
    } else {
        node_of(entry.kind)
    };
    let element = match node {
        Some("link" | "footnote_ref") => Some("a"),
        Some("image") => Some("img"),
        _ => None,
    };
    let direct_verified =
        cx.verified.contains(&index) && element.is_some_and(|e| !cx.other_findings.contains(e));
    let direct_denied = cx.denied_check && matches!(entry.url, Some(None));
    let node = node.unwrap_or("");
    let element_flagged = !direct_verified && elements(node).iter().any(|e| cx.flagged.contains(e));
    let verified = direct_verified || !cx.unverified.contains(node);
    let writer_clean = !cx.writer_unknown && !cx.writer_nodes.contains(node);
    if !direct_denied && verified && writer_clean && !element_flagged {
        return;
    }
    degrade(
        entry,
        format!("{} could not be verified during GFM import", entry.kind),
    );
}

/// The finished assessments as diagnostics entries, given the import's other entries, its tree,
/// and the tree's count of each node type (read in the writer's walk of it).
pub(crate) fn finish(
    mut assessed: Vec<Assessed>,
    diagnostics: &[Entry],
    tree: &Value,
    count: &dyn Fn(&str) -> usize,
) -> Vec<Entry> {
    let quick =
        diagnostics.is_empty() && assessed.iter().all(|a| direct(a.kind) && !a.synthetic_lost);
    if !quick {
        let cx = context(&assessed, diagnostics, tree, count);
        for index in 0..assessed.len() {
            let Some(entry) = assessed.get_mut(index) else {
                continue;
            };
            if entry.kind == "definition" {
                continue;
            }
            finish_one(index, entry, &cx);
            let lost = matches!(entry.fidelity, "degraded" | "dropped");
            if let (true, Some(parent)) = (lost, entry.parent)
                && let Some(p) = assessed.get_mut(parent)
            {
                degrade(
                    p,
                    "paragraph contains a construct that could not be verified during GFM import"
                        .to_owned(),
                );
            }
        }
    }
    assessed.into_iter().map(entry).collect()
}

fn entry(a: Assessed) -> Entry {
    let code = DiagnosticCode::from_gfm_kind(a.kind)
        .map_or_else(|| code(a.kind).into(), RecordCode::Known);
    Entry {
        code,
        severity: a.severity.into(),
        channel: "import-assessment".into(),
        message: a.message,
        path: None,
        range: None,
        file: None,
        foreign_type: Some(a.kind.to_owned()),
        included_by: Vec::new(),
        assessment: Some(Assessment {
            source_line: a.line,
            fidelity: a.fidelity.into(),
            confidence: a.confidence.into(),
        }),
    }
}
