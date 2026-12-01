//! GFM abbreviation definitions on import (carve#7065, carve#7123), ported
//! from carve-js `import/src/hub.ts`. The source evidence of each paragraph
//! holding a definition-shaped line is kept before comrak decodes it; after
//! the HTML import, matching paragraph lines become definitions. A
//! definition inside a container moves after the top-level block holding it.

use crate::import::value::Value;
use regex::Regex;
use std::sync::LazyLock;

type Re = LazyLock<Option<Regex>>;

pub(crate) struct Evidence {
    lines: Vec<Option<Candidate>>,
}

impl Evidence {
    /// Applies `back` to every text the scan took from the source.
    pub(crate) fn read_back(&mut self, back: impl Fn(&str) -> Option<String>) {
        for candidate in self.lines.iter_mut().flatten() {
            for text in [&mut candidate.value, &mut candidate.raw] {
                if let Some(value) = back(text) {
                    *text = value;
                }
            }
        }
    }
}

struct Candidate {
    value: String,
    raw: String,
    authored: bool,
}

struct Line<'v> {
    parts: Vec<&'v Value>,
    separator: Option<&'v Value>,
}

struct State<'r> {
    at: usize,
    deferred: Vec<Value>,
    references: &'r super::super::gfm::Evidence,
    /// The document's definition sources by label key, read on first use.
    definitions: Option<Definitions>,
}

/// Definition sources by label key; `""` holds those whose label was not read.
type Definitions = std::collections::HashMap<String, Vec<String>>;

static TAG: Re = LazyLock::new(|| {
    Regex::new(
        r#"<!--[\s\S]*?-->|</?([A-Za-z][A-Za-z0-9:-]*)(?-u:\b)(?:[^<>"']|"[^"]*"|'[^']*')*>"#,
    )
    .ok()
});
static DEFINITION_LINE: Re =
    LazyLock::new(|| Regex::new(r"^(\\)?(\*\[[^\]\r\n]+\]:[^\r\n]*)$").ok());
static CONTAINER_PREFIX: Re = LazyLock::new(|| Regex::new(r"^(?:[ \t]*>[ \t]?)*[ \t]*").ok());
static DEFINITION_PREFIX: Re = LazyLock::new(|| Regex::new(r"^(\*\[[^\]]+\]:[ \t]*)").ok());
static GFM_ESCAPE: Re =
    LazyLock::new(|| Regex::new(r"\\([\x21-\x2F\x3A-\x40\x5B-\x60\x7B-\x7E])").ok());
static OPEN_TAG: Re = LazyLock::new(|| {
    Regex::new(r#"<!--[\s\S]*?-->|<([A-Za-z][A-Za-z0-9:-]*)(?-u:\b)(?:[^<>"']|"[^"]*"|'[^']*')*>"#)
        .ok()
});
static BRACKETED_LABEL: Re = LazyLock::new(|| Regex::new(r"\[((?:\\[\s\S]|[^\\\[\]])*)\]").ok());
static DEFINITION_LABEL: Re = LazyLock::new(|| Regex::new(r"^\[((?:\\[\s\S]|[^\\\[\]])*)\]:").ok());
static TAG_NAME: Re = LazyLock::new(|| Regex::new(r"^</?([A-Za-z][A-Za-z0-9:-]*)(?-u:\b)").ok());

fn html_tags(html: &str) -> impl Iterator<Item = regex::Captures<'_>> {
    TAG.as_ref()
        .into_iter()
        .flat_map(move |re| re.captures_iter(html))
}

fn kind(node: &Value) -> Option<&str> {
    node.get("type").and_then(Value::as_str)
}

fn is_raw_text(name: &str) -> bool {
    matches!(name, "script" | "style" | "textarea")
}

fn is_protected(name: &str) -> bool {
    matches!(name, "code" | "pre" | "script" | "style" | "textarea")
}

fn tag_name(captures: &regex::Captures<'_>) -> Option<String> {
    captures.get(1).map(|m| m.as_str().to_ascii_lowercase())
}

// ---- Source evidence ----

/// A code span that crosses a line ending, folded to one line.
struct FoldedCode {
    start: usize,
    end: usize,
    source: String,
}

fn line_starts(input: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

fn offset(starts: &[usize], line: usize, column: usize) -> Option<usize> {
    Some(starts.get(line.checked_sub(1)?)? + column.checked_sub(1)?)
}

fn folded_code(node: comrak::nodes::Node<'_>, input: &str, starts: &[usize]) -> Option<FoldedCode> {
    let data = node.data.borrow();
    let comrak::nodes::NodeValue::Code(code) = &data.value else {
        return None;
    };
    let pos = data.sourcepos;
    let start = offset(starts, pos.start.line, pos.start.column)?;
    let end = offset(starts, pos.end.line, pos.end.column)? + 1;
    let text = input.get(start..end)?;
    if !text.contains(['\r', '\n']) {
        return None;
    }
    let fence = "`".repeat(code.num_backticks);
    let inner = text.get(fence.len()..text.len().checked_sub(fence.len())?)?;
    let space = |c: Option<char>| matches!(c, Some(' ' | '\r' | '\n'));
    let padded = space(inner.chars().next())
        && space(inner.chars().next_back())
        && !code.literal.bytes().all(|b| b == b' ');
    let body = if padded {
        format!(" {} ", code.literal)
    } else {
        code.literal.clone()
    };
    Some(FoldedCode {
        start,
        end,
        source: format!("{fence}{body}{fence}"),
    })
}

fn folded_paragraph(input: &str, start: usize, end: usize, spans: &[FoldedCode]) -> String {
    let mut at = start;
    let mut out = String::new();
    for code in spans.iter().filter(|c| c.start >= start && c.start < end) {
        out.push_str(input.get(at..code.start).unwrap_or(""));
        out.push_str(&code.source);
        at = code.end;
    }
    out.push_str(input.get(at..end.max(at)).unwrap_or(""));
    out
}

fn candidate(line: &str) -> Option<Candidate> {
    let content = CONTAINER_PREFIX
        .as_ref()
        .map_or(std::borrow::Cow::Borrowed(line), |re| re.replace(line, ""));
    let captures = DEFINITION_LINE.as_ref()?.captures(&content)?;
    let raw = captures.get(2)?.as_str().trim_end().to_string();
    Some(Candidate {
        value: decoded_gfm_text(&raw),
        authored: captures.get(1).is_none(),
        raw,
    })
}

/// The definition-shaped lines of every paragraph of `root`, in order.
pub(crate) fn evidence(root: comrak::nodes::Node<'_>, input: &str) -> Vec<Evidence> {
    use comrak::nodes::NodeValue;
    let starts = line_starts(input);
    let nodes: Vec<_> = root.descendants().collect();
    let spans: Vec<FoldedCode> = nodes
        .iter()
        .filter_map(|n| folded_code(n, input, &starts))
        .collect();
    let mut found = Vec::new();
    for node in nodes {
        if !matches!(node.data.borrow().value, NodeValue::Paragraph) {
            continue;
        }
        let pos = node.data.borrow().sourcepos;
        let (Some(start), Some(end)) = (
            offset(&starts, pos.start.line, pos.start.column),
            offset(&starts, pos.end.line, pos.end.column).map(|e| e + 1),
        ) else {
            continue;
        };
        let source = folded_paragraph(input, start, end.min(input.len()), &spans);
        let lines: Vec<Option<Candidate>> = split_lines(&source).map(candidate).collect();
        if lines.iter().any(Option::is_some) {
            found.push(Evidence { lines });
        }
    }
    found
}

fn split_lines(source: &str) -> impl Iterator<Item = &str> {
    source.split('\n').flat_map(|l| l.split('\r'))
}

/// Character references decoded as the HTML bridge decodes them, with source
/// angle brackets kept as text.
fn decoded_gfm_text(value: &str) -> String {
    if !value.contains('&') {
        return value.to_string();
    }
    let escaped = value.replace('<', "&lt;").replace('>', "&gt;");
    let dom = crate::import::parse::fragment(&format!("<span>{escaped}</span>"));
    dom.children(dom.root)
        .iter()
        .map(|&id| dom.plain(id))
        .collect()
}

fn decoded_gfm_escapes(value: &str) -> String {
    GFM_ESCAPE.as_ref().map_or_else(
        || value.to_string(),
        |re| re.replace_all(value, "$1").into_owned(),
    )
}

// ---- Tree restore ----

fn paragraph_lines(node: &Value) -> Option<Vec<Line<'_>>> {
    if kind(node) != Some("paragraph") {
        return None;
    }
    let children = node.get("children")?.as_array()?;
    let mut lines = vec![Line {
        parts: Vec::new(),
        separator: None,
    }];
    for child in children {
        if matches!(kind(child), Some("soft_break" | "hard_break")) {
            if let Some(last) = lines.last_mut() {
                last.separator = Some(child);
            }
            lines.push(Line {
                parts: Vec::new(),
                separator: None,
            });
        } else if let Some(last) = lines.last_mut() {
            last.parts.push(child);
        }
    }
    Some(lines)
}

fn definition_line_text<'v>(line: &Line<'v>) -> Option<&'v str> {
    match line.parts.as_slice() {
        [only] if kind(only) == Some("text") => only.get("value").and_then(Value::as_str),
        _ => None,
    }
}

fn line_matches(line: &Line<'_>, expected: &Candidate) -> bool {
    if definition_line_text(line) == Some(decoded_gfm_escapes(&expected.value).as_str()) {
        return true;
    }
    let Some(prefix) = DEFINITION_PREFIX
        .as_ref()
        .and_then(|re| re.captures(&expected.value))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
    else {
        return false;
    };
    let Some(first) = line.parts.first() else {
        return false;
    };
    let text = |node: &Value| {
        node.get("value")
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    match kind(first) {
        Some("text") => text(first).is_some_and(|v| v.starts_with(&decoded_gfm_escapes(prefix))),
        // A later emphasis marker can pair with the opening `*` of an authored definition.
        Some("emphasis") => first
            .get("children")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
            .filter(|lead| kind(lead) == Some("text"))
            .and_then(text)
            .is_some_and(|v| v.starts_with(prefix.get(1..).unwrap_or(""))),
        _ => false,
    }
}

fn evidence_matches(lines: &[Line<'_>], evidence: &Evidence) -> bool {
    if lines.len() != evidence.lines.len() {
        return false;
    }
    let mut matched = false;
    for (line, expected) in lines.iter().zip(&evidence.lines) {
        let Some(expected) = expected else {
            continue;
        };
        if !line_matches(line, expected) {
            return false;
        }
        matched = true;
    }
    matched
}

fn has_strong(parts: &[&Value]) -> bool {
    let mut pending: Vec<&Value> = parts.to_vec();
    while let Some(part) = pending.pop() {
        if kind(part) == Some("strong") {
            return true;
        }
        if let Some(children) = part.get("children").and_then(Value::as_array) {
            pending.extend(children);
        }
    }
    false
}

fn parsed_definitions(value: &str) -> Option<Vec<Value>> {
    let tree = crate::write::parse_plain(&format!("{value}\n"))?;
    let children = tree.get("children")?.as_array()?;
    let definition = |c: &serde_json::Value| c["type"] == "abbreviation_def";
    (!children.is_empty() && children.iter().all(definition))
        .then(|| children.iter().cloned().map(Value::from).collect())
}

fn definitions_for_line(
    line: &Line<'_>,
    candidate: Option<&Candidate>,
    state: &mut State<'_>,
) -> Option<Vec<Value>> {
    let candidate = candidate.filter(|c| c.authored)?;
    if has_strong(&line.parts) {
        return None;
    }
    if line.parts.len() <= 1 {
        return parsed_definitions(&candidate.value);
    }
    let definitions = state
        .definitions
        .get_or_insert_with(|| definitions_by_label(&state.references.definition_sources()));
    parsed_definitions(&formatted_source(&candidate.raw, line, definitions))
}

/// A label as micromark identifies it: whitespace collapsed, case folded.
fn label_key(label: &str) -> String {
    label
        .split([' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .to_uppercase()
        .to_lowercase()
}

fn definitions_by_label(sources: &[String]) -> Definitions {
    let mut found = Definitions::new();
    for source in sources {
        let key = DEFINITION_LABEL
            .as_ref()
            .and_then(|re| re.captures(source))
            .and_then(|c| c.get(1))
            .map_or_else(String::new, |label| label_key(label.as_str()));
        found.entry(key).or_default().push(source.clone());
    }
    found
}

/// The document's definitions that the bracketed text of `source` can name,
/// after it, so its reference links resolve as in the document (carve#7138).
fn with_references(source: &str, definitions: &Definitions) -> Option<String> {
    let mut used: Vec<&str> = Vec::new();
    let labels = BRACKETED_LABEL
        .as_ref()
        .into_iter()
        .flat_map(|re| re.captures_iter(source))
        .filter_map(|c| c.get(1).map(|label| label_key(label.as_str())));
    for key in labels.chain(std::iter::once(String::new())) {
        for entry in definitions.get(&key).into_iter().flatten() {
            if !used.contains(&entry.as_str()) {
                used.push(entry);
            }
        }
    }
    (!used.is_empty()).then(|| format!("{source}\n\n{}\n", used.join("\n\n")))
}

fn paragraph_run(node: &Value, lines: &[&Line<'_>]) -> Value {
    let mut children = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        children.extend(line.parts.iter().map(|p| (*p).clone()));
        if let Some(separator) = line.separator.filter(|_| i + 1 < lines.len()) {
            children.push(separator.clone());
        }
    }
    let mut out = node.clone();
    if let Some(map) = out.as_object_mut() {
        map.insert("children".into(), Value::Array(children));
    }
    out
}

fn restored_paragraph(
    node: &Value,
    lines: &[Line<'_>],
    evidence: &Evidence,
    state: &mut State<'_>,
    root: bool,
) -> Option<Vec<Value>> {
    let mut result = Vec::new();
    let mut pending: Vec<&Line<'_>> = Vec::new();
    let mut delayed = Vec::new();
    let mut restored = false;
    for (i, line) in lines.iter().enumerate() {
        let candidate = evidence.lines.get(i).and_then(Option::as_ref);
        let Some(definitions) = definitions_for_line(line, candidate, state) else {
            pending.push(line);
            continue;
        };
        restored = true;
        if !pending.is_empty() {
            delayed.extend(definitions);
        } else if root {
            result.extend(definitions);
        } else {
            state.deferred.extend(definitions);
        }
    }
    if !pending.is_empty() {
        result.push(paragraph_run(node, &pending));
    }
    if root {
        result.extend(delayed);
    } else {
        state.deferred.extend(delayed);
    }
    restored.then_some(result)
}

fn append_restored_paragraph(
    result: &mut Vec<Value>,
    node: &Value,
    evidence: &[Evidence],
    state: &mut State<'_>,
    root: bool,
) -> bool {
    let (Some(lines), Some(next)) = (paragraph_lines(node), evidence.get(state.at)) else {
        return false;
    };
    if !evidence_matches(&lines, next) {
        return false;
    }
    state.at += 1;
    let Some(restored) = restored_paragraph(node, &lines, next, state, root) else {
        return false;
    };
    result.extend(restored);
    true
}

fn append_restored_branch(
    result: &mut Vec<Value>,
    node: Value,
    evidence: &[Evidence],
    state: &mut State<'_>,
) {
    let mut node = node;
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        result.push(node);
        return;
    };
    let taken = std::mem::take(children);
    let nested = restore_children(taken, evidence, state, false);
    if let Some(map) = node.as_object_mut() {
        map.insert("children".into(), Value::Array(nested));
    }
    result.push(node);
}

fn restore_children(
    nodes: Vec<Value>,
    evidence: &[Evidence],
    state: &mut State<'_>,
    root: bool,
) -> Vec<Value> {
    let mut result = Vec::with_capacity(nodes.len());
    for node in nodes {
        if !append_restored_paragraph(&mut result, &node, evidence, state, root) {
            append_restored_branch(&mut result, node, evidence, state);
        }
        if root && !state.deferred.is_empty() {
            result.append(&mut state.deferred);
        }
    }
    result
}

/// Turn authored definition lines of the imported tree into definitions.
pub(crate) fn restore(
    children: &mut Vec<Value>,
    evidence: &[Evidence],
    references: &super::super::gfm::Evidence,
) {
    if !evidence
        .iter()
        .any(|e| e.lines.iter().flatten().any(|c| c.authored))
    {
        return;
    }
    let mut state = State {
        at: 0,
        deferred: Vec::new(),
        references,
        definitions: None,
    };
    let taken = std::mem::take(children);
    *children = restore_children(taken, evidence, &mut state, true);
}

// ---- Formatted expansions ----

/// The writer's spelling of the line, used when its expansion has no
/// importable form.
fn raw_source(line: &Line<'_>) -> String {
    let parts: Vec<serde_json::Value> = line.parts.iter().map(|p| p.to_json()).collect();
    let doc = serde_json::json!({"type": "document", "children": [{"type": "paragraph", "children": parts}]});
    let (source, _) = crate::write::write_value(&doc, &crate::write::Settings::default());
    let source = source.trim_end();
    match source.strip_prefix("\\*") {
        Some(rest) => format!("*{rest}"),
        None => source.to_string(),
    }
}

fn unique(base: char, extra: char, text: &str) -> String {
    let mut out = base.to_string();
    while text.contains(&out) {
        out.push(extra);
    }
    out
}

fn expansion_html(prefixed: &str) -> String {
    let mut options = comrak::Options::default();
    options.extension.strikethrough = true;
    options.render.r#unsafe = true;
    comrak::markdown_to_html(prefixed, &options)
}

/// A formatted expansion follows the same GFM-to-HTML import path as
/// ordinary inline content, keeping the released 0.1 spelling of strike.
fn formatted_source(value: &str, line: &Line<'_>, definitions: &Definitions) -> String {
    formatted_expansion(value, definitions).unwrap_or_else(|| raw_source(line))
}

/// A temporary expansion has its reference definitions in the caller's document.
fn contextual_source(imported: &super::super::import::Imported) -> Option<String> {
    if imported.diagnostics.is_empty() {
        return Some(imported.source.clone());
    }
    if imported
        .diagnostics
        .iter()
        .any(|entry| entry.code != "field-unspellable")
    {
        return None;
    }
    let doc = imported.tree.value().ok()?;
    let mut keys = std::collections::HashSet::new();
    let mut pending = vec![&doc];
    while let Some(node) = pending.pop() {
        if node.get("type").and_then(serde_json::Value::as_str) == Some("link")
            && node.get("href").is_some()
            && let Some(key) = node.get("key").and_then(serde_json::Value::as_str)
        {
            keys.insert(crate::chars::fold_label(key));
        }
        if let Some(children) = node.get("children").and_then(serde_json::Value::as_array) {
            pending.extend(children);
        }
    }
    if keys.is_empty() {
        return None;
    }
    let settings = crate::write::Settings {
        link_keys: Some(std::sync::Arc::new(keys)),
        ..crate::write::Settings::default()
    };
    let (source, diagnostics) = crate::write::write_value(&doc, &settings);
    (!crate::write::has_loss(&diagnostics)).then_some(source)
}

fn formatted_expansion(value: &str, definitions: &Definitions) -> Option<String> {
    let lead = DEFINITION_PREFIX.as_ref()?.find(value)?;
    let (head, expansion) = value.split_at(lead.end());
    let prefix = unique('\u{E200}', '\u{E201}', expansion) + " ";
    let prefixed = format!("{prefix}{expansion}");
    let referenced = with_references(&prefixed, definitions);
    let with_prefix = expansion_html(referenced.as_deref().unwrap_or(&prefixed));
    let rendered = format!("<p>{}", with_prefix.strip_prefix(&format!("<p>{prefix}"))?);
    let marker = unique('\u{E000}', '\u{E001}', &rendered);
    let (html, markers) = raw_code_tags(&rendered, expansion, &prefix)?;
    let (html, markers) = raw_comments(html, markers);
    let html = strike_html(&html, &marker);
    let imported = match &referenced {
        Some(source) => super::super::import::import_document_edited(&html, |tree| {
            if let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) {
                super::super::gfm::restore_expansion_references(children, source);
            }
        }),
        None => {
            super::super::import::import_document(&html, &super::super::ImportOptions::default())
        }
    }
    .ok()?;
    let source = contextual_source(&imported)?;
    let inline = inline_breaks(source.trim_end(), &html)?;
    let mut normalized = inline.replace(&marker, "~");
    for (token, tag) in &markers {
        normalized = normalized.replace(token, tag);
    }
    Some(format!("{head}{normalized}"))
}

fn update_protected(stack: &mut Vec<String>, name: &str, tag: &str) {
    // Inside raw text only the element's own closer is a tag.
    if let Some(top) = stack.last().filter(|top| is_raw_text(top)) {
        if tag.starts_with("</") && name == top {
            stack.pop();
        }
        return;
    }
    if tag.starts_with("</") {
        if stack.last().is_some_and(|last| last == name) {
            stack.pop();
        }
    } else if !tag.ends_with("/>") {
        stack.push(name.to_string());
    }
}

struct OpenStrike {
    name: String,
    start: usize,
    end: usize,
    plain: bool,
}

fn record_strike(
    tag: &regex::Captures<'_>,
    open: &mut Vec<OpenStrike>,
    spans: &mut Vec<(usize, usize)>,
) {
    let Some(name) = tag_name(tag).filter(|n| matches!(n.as_str(), "del" | "s" | "strike")) else {
        return;
    };
    let Some(whole) = tag.get(0) else {
        return;
    };
    let text = whole.as_str();
    if text.starts_with("</") {
        if open.last().is_none_or(|prior| prior.name != name) {
            return;
        }
        if let Some(prior) = open.pop().filter(|p| p.plain) {
            spans.push((prior.start, prior.end));
            spans.push((whole.start(), whole.end()));
        }
    } else if !text.ends_with("/>") {
        let plain =
            text.to_ascii_lowercase() == format!("<{name}>") && !open.iter().any(|p| p.plain);
        open.push(OpenStrike {
            name,
            start: whole.start(),
            end: whole.end(),
            plain,
        });
    }
}

/// The source ranges of paired strike tags; tags inside code and quoted
/// attributes do not count.
fn strike_spans(html: &str) -> Vec<(usize, usize)> {
    let mut open = Vec::new();
    let mut spans = Vec::new();
    let mut protected = Vec::new();
    for tag in html_tags(html) {
        if let Some(name) = tag_name(&tag).filter(|n| is_protected(n)) {
            update_protected(&mut protected, &name, &tag[0]);
            continue;
        }
        if protected.is_empty() {
            record_strike(&tag, &mut open, &mut spans);
        }
    }
    spans
}

fn strike_html(html: &str, marker: &str) -> String {
    let mut spans = strike_spans(html);
    if spans.is_empty() {
        return html.to_string();
    }
    spans.sort_unstable();
    let mut out = String::new();
    let mut at = 0;
    for (start, end) in spans {
        out.push_str(html.get(at..start).unwrap_or(""));
        out.push_str(marker);
        at = end;
    }
    out.push_str(html.get(at..).unwrap_or(""));
    out
}

fn break_tags(html: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut protected = Vec::new();
    for tag in html_tags(html) {
        let name = tag_name(&tag);
        match name.as_deref() {
            Some(n) if is_protected(n) => update_protected(&mut protected, n, &tag[0]),
            Some("br") if protected.is_empty() && !tag[0].starts_with("</") => {
                tags.push(tag[0].to_string());
            }
            _ => {}
        }
    }
    tags
}

/// An authored HTML break stays raw inline syntax inside a one-line definition.
fn inline_breaks(source: &str, html: &str) -> Option<String> {
    let tags = break_tags(html);
    if tags.len() != source.matches("\\\n").count() {
        return (!source.contains('\n')).then(|| source.to_string());
    }
    let mut out = source.to_string();
    for tag in tags {
        out = out.replacen("\\\n", &raw_tag(&tag), 1);
    }
    Some(out)
}

fn raw_tag(tag: &str) -> String {
    let longest = tag.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    format!("{fence}{tag}{fence}{{=html}}")
}

/// The first match of the JavaScript pattern ``/(`+)[\s\S]*?\1/`` at or after `from`.
fn backtick_span(text: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut at = from;
    while at < bytes.len() {
        if bytes.get(at) == Some(&b'`') {
            let run = bytes
                .get(at..)
                .unwrap_or_default()
                .iter()
                .take_while(|&&b| b == b'`')
                .count();
            for len in (1..=run).rev() {
                let fence = text.get(at..at + len).unwrap_or("");
                if let Some(close) = text.get(at + len..).and_then(|rest| rest.find(fence)) {
                    return Some((at, at + len + close + len));
                }
            }
        }
        at += 1;
    }
    None
}

fn without_backtick_spans(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some((start, end)) = backtick_span(text, at) {
        out.push_str(text.get(at..start).unwrap_or(""));
        at = end;
    }
    out.push_str(text.get(at..).unwrap_or(""));
    out
}

type Markers = Vec<(String, String)>;

/// `<name\b[^>]*>[\s\S]*?<[^>]+>[\s\S]*?</name>`, case-insensitive. A scan, since
/// compiling that pattern costs more than importing a large document.
fn has_nested_tag(text: &str, name: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let open = format!("<{name}");
    let mut from = 0;
    let opener_end = loop {
        let Some(at) = lower[from..].find(&open).map(|at| at + from + open.len()) else {
            return false;
        };
        if !bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            break at;
        }
        from = at;
    };
    let Some(mut at) = lower[opener_end..].find('>').map(|at| at + opener_end + 1) else {
        return false;
    };
    let inner_end = loop {
        let Some(lt) = lower[at..].find('<').map(|lt| lt + at) else {
            return false;
        };
        let Some(gt) = lower[lt + 1..].find('>').map(|gt| gt + lt + 1) else {
            return false;
        };
        if gt > lt + 1 {
            break gt + 1;
        }
        at = lt + 1;
    };
    lower[inner_end..].contains(&format!("</{name}>"))
}

/// An HTML comment in an expansion stays raw inline HTML, as in 0.1; the HTML importer would drop it.
fn raw_comments(html: String, mut markers: Markers) -> (String, Markers) {
    if !html.contains("<!--") {
        return (html, markers);
    }
    let base = unique('\u{E200}', '\u{E201}', &html);
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    // Tags are matched too, so comment-like text inside a quoted attribute value stays literal.
    for tag in html_tags(&html) {
        let Some(whole) = tag.get(0).filter(|m| m.as_str().starts_with("<!--")) else {
            continue;
        };
        let token = format!("{base}{}{base}", markers.len());
        out.push_str(&html[at..whole.start()]);
        out.push_str(&token);
        markers.push((token, raw_tag(whole.as_str())));
        at = whole.end();
    }
    out.push_str(&html[at..]);
    (out, markers)
}

fn raw_code_tags(html: &str, expansion: &str, prefix: &str) -> Option<(String, Markers)> {
    let authored = without_backtick_spans(expansion);
    let raw_text = OPEN_TAG.as_ref().is_some_and(|re| {
        re.captures_iter(&authored)
            .any(|tag| tag_name(&tag).is_some_and(|name| is_raw_text(&name)))
    });
    let nested = has_nested_tag(&authored, "code") || has_nested_tag(&authored, "pre");
    if !raw_text && !nested {
        return Some((html.to_string(), Vec::new()));
    }
    let base = unique('\u{E100}', '\u{E101}', html);
    if backtick_span(expansion, 0).is_some() {
        return raw_code_tags_beside_spans(html, expansion, prefix, &base);
    }
    let mut markers = Vec::new();
    let mut out = String::new();
    let mut at = 0;
    let mut protected = Vec::new();
    for tag in html_tags(html) {
        let whole = tag.get(0)?;
        let name = tag_name(&tag);
        let outer = name.as_deref().is_some_and(is_protected);
        if outer || !protected.is_empty() {
            let token = format!("{base}{}{base}", markers.len());
            out.push_str(html.get(at..whole.start()).unwrap_or(""));
            out.push_str(&token);
            markers.push((token, raw_tag(whole.as_str())));
            at = whole.end();
        }
        if let (true, Some(name)) = (outer, name) {
            update_protected(&mut protected, &name, whole.as_str());
        }
    }
    out.push_str(html.get(at..).unwrap_or(""));
    Some((out, markers))
}

struct SourceItem {
    start: usize,
    tag: Option<String>,
}

/// Source code spans and raw tags in order, tags inside code spans omitted.
fn raw_code_source_items(expansion: &str, prefix: &str) -> Vec<SourceItem> {
    use comrak::nodes::NodeValue;
    let arena = comrak::Arena::new();
    let mut options = comrak::Options::default();
    options.extension.strikethrough = true;
    let text = format!("{prefix}{expansion}");
    let root = comrak::parse_document(&arena, &text, &options);
    let code: Vec<(usize, usize)> = root
        .descendants()
        .filter_map(|n| {
            let data = n.data.borrow();
            if !matches!(data.value, NodeValue::Code(_)) || data.sourcepos.start.line != 1 {
                return None;
            }
            let start = (data.sourcepos.start.column - 1).checked_sub(prefix.len())?;
            let end = data.sourcepos.end.column.checked_sub(prefix.len())?;
            Some((start, end))
        })
        .collect();
    let mut items: Vec<SourceItem> = code
        .iter()
        .map(|&(start, _)| SourceItem { start, tag: None })
        .collect();
    let mut at = 0;
    for m in TAG
        .as_ref()
        .into_iter()
        .flat_map(|re| re.find_iter(expansion))
    {
        while code.get(at).is_some_and(|c| c.1 <= m.start()) {
            at += 1;
        }
        if code.get(at).is_some_and(|c| c.0 <= m.start()) {
            continue;
        }
        items.push(SourceItem {
            start: m.start(),
            tag: Some(m.as_str().to_string()),
        });
    }
    items.sort_by_key(|item| item.start);
    items
}

fn after_generated_code(html: &str, at: usize) -> Option<usize> {
    let open = at + html.get(at..)?.find("<code>")?;
    let close = open + 6 + html.get(open + 6..)?.find("</code>")?;
    Some(close + 7)
}

/// Keep raw code tags while leaving the HTML wrappers generated by backtick
/// spans alone.
fn raw_code_tags_beside_spans(
    html: &str,
    expansion: &str,
    prefix: &str,
    base: &str,
) -> Option<(String, Markers)> {
    let mut markers = Vec::new();
    let mut protected = Vec::new();
    let mut out = String::new();
    let mut source_at = 0;
    let mut html_at = 0;
    for item in raw_code_source_items(expansion, prefix) {
        let Some(tag) = item.tag else {
            html_at = after_generated_code(html, html_at)?;
            continue;
        };
        let found = html_at + html.get(html_at..)?.find(&tag)?;
        html_at = found + tag.len();
        let Some(name) = TAG_NAME
            .as_ref()
            .and_then(|re| re.captures(&tag))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_ascii_lowercase())
        else {
            continue;
        };
        let outer = is_protected(&name);
        if outer || !protected.is_empty() {
            let token = format!("{base}{}{base}", markers.len());
            out.push_str(html.get(source_at..found).unwrap_or(""));
            out.push_str(&token);
            markers.push((token, raw_tag(&tag)));
            source_at = found + tag.len();
        }
        if outer {
            update_protected(&mut protected, &name, &tag);
        }
    }
    out.push_str(html.get(source_at..).unwrap_or(""));
    Some((out, markers))
}

#[cfg(test)]
mod tests {
    use super::has_nested_tag;

    #[test]
    fn nested_tag_scan_matches_the_carve_js_pattern() {
        let atoms = [
            "<code>", "<CODE x>", "<codex>", "<pre>", "</code>", "</PRE>", "<br>", "<>", "<", ">",
            "a", "\n", "`", "<b\n>", "</pre>", "<code",
        ];
        for name in ["code", "pre"] {
            let pattern = regex::Regex::new(&format!(
                r"(?i)<{name}\b[^>]*>[\s\S]*?<[^>]+>[\s\S]*?</{name}>"
            ));
            assert!(pattern.is_ok());
            let Ok(re) = pattern else { return };
            let mut seed = 5027_u64;
            for _ in 0..20_000 {
                let mut text = String::new();
                for _ in 0..(seed % 7 + 1) {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    text.push_str(
                        atoms
                            .get((seed >> 33) as usize % atoms.len())
                            .copied()
                            .unwrap_or(""),
                    );
                }
                assert_eq!(has_nested_tag(&text, name), re.is_match(&text), "{text:?}");
            }
        }
    }
}
