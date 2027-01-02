//! The block nodes as Carve source: the layout of C2-W-017 to C2-W-034 and the
//! canonical forms of C2-W-035 to C2-W-060. A block writes its lines behind
//! `prefix`, the prefix of its containers.

use super::attrs::{
    BlockParts, ListMarkers, brace_block, is_name, list_markers, ordered_style_pair, plain_block,
    quoted, same_list_kind,
};
use super::backtick_kind::escape_backtick_kind;
use super::hard_break_div::uses_hard_break_opener;
use super::inline::{
    BARE_BREAKS, IN_FIGURE_GROUP, braced_comment, empty_wrapper, is_blank_content, label_text,
    line_comment_text, line_nodes, lose_left_out, space_before_closer, write_content,
    write_inlines, write_title, writes_nothing,
};
use super::node::{
    N, caption, children, classes, has, id, int, list, marker, marker_start, s, task, task_mark,
    text,
};
use super::raw_text;
use super::read_form::lose_unread_entries;
use super::state::{Below, Writer, emit, emit_lines, lose, lose_to_fallback, note_place};
use super::table::{table_attribute, write_table};
use crate::ast::NodeKind;
use crate::syntax::{div_kind, is_fence_word};
use crate::view::{Arr, V};
use crate::write::grammar::{self, ch};
use crate::write::node::kind;
use serde_json::Value;

const MAX_HEADING_LEVEL: i64 = 6;
/// C2-W-028: the blank lines that keep two lists of one kind apart.
const LIST_BOUNDARY_BLANKS: usize = 3;

fn refs(nodes: Arr<'_>) -> Vec<V<'_>> {
    nodes.iter().collect()
}

/// C2-W-047: the attributes of a block, as one brace block on the line above it.
fn attribute_line(w: &mut Writer<'_>, node: V<'_>, prefix: &str, extra: &BlockParts) {
    if w.attribute_lines.prewritten == Some(id(node)) {
        w.attribute_lines.prewritten = None;
        return;
    }
    let block = brace_block(node, extra);
    if !block.is_empty() {
        emit(w, prefix, &block);
    }
}

pub fn is_fenced(w: &Writer<'_>, node: V<'_>) -> bool {
    w.fact(node).and_then(|f| f.fenced) == Some(true)
}

fn has_colon_run(w: &Writer<'_>, node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::BlockQuote => is_fenced(w, node),
        NodeKind::Div
        | NodeKind::Admonition
        | NodeKind::Directive
        | NodeKind::FigureGroup
        | NodeKind::LineBlock => true,
        _ => false,
    }
}

/// The colon run of the source form of `node`, or 0 where that form has none.
fn extension_run(node: V<'_>) -> usize {
    node.get("source")
        .filter(|source| s(*source, "form") == Some("div"))
        .and_then(super::extension::source_spelling)
        .map_or(0, |spelling| {
            spelling
                .bytes()
                .take_while(|&b| b == grammar::DIV_FENCE.mark)
                .count()
        })
}

/// The longest colon run written below `root`, kept for each node on the way. The open nodes wait in a `Vec`: the
/// flattened tree of a chain of includes nests past the depth of one file. C2-N-080: the writer never writes the
/// children of an include, so they have no run.
pub(super) fn runs_below(w: &mut Writer<'_>, root: V<'_>) -> usize {
    if let Some(&known) = w.colon_runs.get(&id(root)) {
        return known;
    }
    // A node, its children that are left, and the longest run in the others.
    let mut around = Vec::new();
    let mut level = (root, children(root).iter(), 0);
    loop {
        let (node, left, longest) = &mut level;
        if let Some(child) = left.next() {
            let run = if kind(child) == NodeKind::Include {
                0
            } else if kind(child) == NodeKind::BlockExtension {
                extension_run(child)
            } else if let Some(&known) = w.colon_runs.get(&id(child)) {
                known + usize::from(has_colon_run(w, child))
            } else {
                let inner = (child, children(child).iter(), 0);
                around.push(std::mem::replace(&mut level, inner));
                continue;
            };
            *longest = run.max(*longest);
            continue;
        }
        let run = match *longest {
            0 => 0,
            run => run.max(grammar::DIV_FENCE.prefix.len()),
        };
        let done = *node;
        w.colon_runs.insert(id(done), run);
        let Some(outer) = around.pop() else {
            return run;
        };
        level = outer;
        level.2 = level.2.max(run + usize::from(has_colon_run(w, done)));
    }
}

/// C2-W-039: the shortest colon run of at least three that is longer than the run of every div inside.
fn colon_run(w: &mut Writer<'_>, node: V<'_>) -> String {
    grammar::DIV_FENCE.run(runs_below(w, node) + 1)
}

fn is_left_open(w: &Writer<'_>, node: V<'_>) -> bool {
    w.form(node) > 0
}

/// The lines of a verbatim value. C2-W-033: a value with no final line break is written with one.
fn value_lines<'v>(w: &mut Writer<'_>, node: V<'v>) -> Vec<&'v str> {
    let value = text(node);
    if value.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = value.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    } else {
        lose(w, node, Some("value"));
    }
    lines
}

/// C2-W-040: the quoted title and the label of an opener.
fn opener_tail(w: &mut Writer<'_>, node: V<'_>, title: Option<&str>, spelled: &str) -> String {
    let mut out = String::new();
    match title {
        Some(t) if t.contains('\n') => lose(w, node, Some("title")),
        Some(_) => {
            out.push_str(" \"");
            out.push_str(spelled);
            out.push('"');
        }
        None => {}
    }
    let Some(label) = s(node, "groupLabel") else {
        return out;
    };
    if label.contains(ch::LABEL_END) || label.contains('\n') {
        lose(w, node, Some("groupLabel"));
    } else {
        out.push_str(" [");
        out.push_str(label);
        out.push(']');
    }
    out
}

fn fence_info(w: &mut Writer<'_>, node: V<'_>) -> String {
    if kind(node) == NodeKind::RawBlock {
        let format = s(node, "format").unwrap_or("");
        if !is_fence_word(format, true) {
            lose(w, node, Some("format"));
        }
        return format!("={format}");
    }
    let syntax = s(node, "syntax").unwrap_or("");
    if syntax.is_empty() || is_fence_word(syntax, false) {
        return syntax.to_string();
    }
    lose(w, node, Some("syntax"));
    String::new()
}

fn holds_fence_mark(title: &str) -> bool {
    title.as_bytes().contains(&grammar::CODE_FENCE.mark)
}

/// Whether the opener of a code block can hold `title`.
pub(super) fn is_code_title_spelled(title: &str) -> bool {
    !holds_fence_mark(title) && !title.contains('\n')
}

fn code_title(w: &mut Writer<'_>, node: V<'_>) -> Option<String> {
    let title = list(node, "title")?;
    if title.iter().any(|p| kind(p) != NodeKind::Text) {
        lose(w, node, Some("title"));
    }
    let t = super::node::plain_text(title);
    if holds_fence_mark(&t) {
        lose(w, node, Some("title"));
        return None;
    }
    Some(t)
}

/// How far the lead of the current line reaches past `prefix`: a task box, a label or attributes on a marker line.
fn lead_indent(w: &Writer<'_>, prefix: &str) -> usize {
    w.lead
        .as_ref()
        .map_or(0, |l| columns_past(l, prefix).saturating_sub(w.lead_skip))
}

/// Columns count characters: a label such as `[^é]: ` is one column per character, not per byte, and a tab reaches the
/// next tab stop, as the parser reads it.
fn columns(text: &str) -> usize {
    text.chars().fold(0, crate::block::line::Cursor::col_after)
}

/// The columns `line` takes beyond those of `prefix`. A line that starts with the prefix counts only
/// what follows, unless a tab there depends on the column it starts at.
fn columns_past(line: &str, prefix: &str) -> usize {
    match line.strip_prefix(prefix) {
        Some(tail) if !tail.contains('\t') => tail.chars().count(),
        _ => columns(line).saturating_sub(columns(prefix)),
    }
}

/// C2-B-029: an opener behind a lead strips up to its indent from each line. Where a line starts with whitespace, the
/// lines and the closer stand at the opener's column (C2-W-033); otherwise at the content column (C2-W-024).
fn body_prefix(w: &Writer<'_>, prefix: &str, lines: &[&str]) -> String {
    let indent = lead_indent(w, prefix);
    if indent == 0 || !lines.iter().any(|l| l.starts_with([' ', '\t'])) {
        return prefix.to_string();
    }
    format!("{prefix}{}", " ".repeat(indent))
}

fn code_block(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    attribute_line(w, node, prefix, &BlockParts::default());
    let lines = value_lines(w, node);
    let mut info = fence_info(w, node);
    // The lines of a format below its first one read as lines of the block.
    let body = info.split('\n').skip(1).chain(lines.iter().copied());
    let run = grammar::CODE_FENCE.around(body);
    if raw_text::is_text(node) {
        let opener = format!("{run}{info}");
        let source = [&[opener.as_str()], lines.as_slice(), &[run.as_str()]].concat();
        let is_in_item = prefix.ends_with("  ");
        let source = raw_text::spelled(&source.join("\n"), is_in_item, &w.link_keys);
        for line in source.split('\n') {
            emit(w, prefix, line);
        }
        return;
    }
    if kind(node) == NodeKind::CodeBlock {
        let title = code_title(w, node);
        let spelled = title.as_deref().map_or(String::new(), |t| {
            let q = super::lint_marks::quoted_title(w, node, t);
            q.get(1..q.len() - 1).unwrap_or("").to_string()
        });
        info.push_str(&opener_tail(w, node, title.as_deref(), &spelled));
    }
    let inner = body_prefix(w, prefix, &lines);
    emit_lines(w, prefix, "", &(run.clone() + &info));
    for line in lines {
        emit(w, &inner, line);
    }
    if !is_left_open(w, node) {
        emit(w, &inner, &run);
    }
}

/// C2-W-059: a line comment, and a comment block with the shortest percent run its body allows.
fn comment(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    let value = text(node);
    attribute_line(w, node, prefix, &BlockParts::default());
    if s(node, "form") != Some("block") {
        let line = if s(node, "form") == Some("braced") {
            if value.contains('\n') {
                lose(w, node, Some("value"));
            }
            braced_comment(value)
        } else {
            line_comment_text(w, node, value)
        };
        emit(w, prefix, &line);
        return;
    }
    let lines: Vec<&str> = if value.is_empty() {
        Vec::new()
    } else {
        value.split('\n').collect()
    };
    let run = grammar::COMMENT_FENCE.around(lines.iter().copied());
    let inner = body_prefix(w, prefix, &lines);
    emit(w, prefix, &run);
    for line in lines {
        emit(w, &inner, line);
    }
    if !is_left_open(w, node) {
        emit(w, &inner, &run);
    }
}

fn frontmatter(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    let format = s(node, "format").unwrap_or("yaml");
    let leading = w.leading_frontmatter == Some(id(node));
    if !leading {
        attribute_line(w, node, prefix, &BlockParts::default());
    }
    emit(
        w,
        prefix,
        &if format == "yaml" && leading {
            grammar::FRONTMATTER.to_string()
        } else {
            format!("{}{format}", grammar::FRONTMATTER)
        },
    );
    for line in value_lines(w, node) {
        emit(w, prefix, line);
    }
    emit(w, prefix, grammar::FRONTMATTER);
}

/// C2-W-117: below another entry of its list, the attribute line of a term reads back as text or ends the list.
fn leaf_attribute_line(w: &mut Writer<'_>, node: N<'_>, prefix: &str) {
    if kind(node) != NodeKind::DefinitionTerm || w.attribute_lines.opening_term == Some(id(node)) {
        attribute_line(w, node, prefix, &BlockParts::default());
    }
}

fn text_leaf<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    prefix: &str,
    flags: u32,
    mark: &str,
    indent: &str,
) {
    // C2-W-117: a marker without content reads back as text.
    let blank = kind(node) != NodeKind::Paragraph && is_blank_content(children(node));
    if children(node).is_empty() || blank {
        lose_left_out(w, node);
        return;
    }
    leaf_attribute_line(w, node, prefix);
    if kind(node) == NodeKind::Paragraph {
        note_place(w, node, prefix);
    }
    let top = w.lead.is_none() && prefix.is_empty() && w.top_blocks.contains(&id(node));
    // C2-B-154: continuation lines stand past the leaf's marker, which a lead wider than the body column moves.
    let behind = if indent.is_empty() {
        0
    } else {
        lead_indent(w, prefix)
    };
    let indent = if behind == 0 {
        std::borrow::Cow::Borrowed(indent)
    } else {
        std::borrow::Cow::Owned(format!("{}{indent}", " ".repeat(behind)))
    };
    w.lead = Some(w.lead.take().unwrap_or_else(|| prefix.to_string()) + mark);
    if let Some(authored) = w.authored_leaves.contents.get(&id(node)).cloned() {
        w.authored_leaves.starts.insert(id(node), w.lines.len());
        emit_lines(w, prefix, &indent, &authored);
        return;
    }
    let nodes = refs(children(node));
    escape_backtick_kind(w, &nodes);
    let mut content = write_content(w, &nodes, flags);
    // C2-W-154: no escape keeps an em dash node, so a first line that reads as a
    // typed metadata opener is indented by one space, which C2-B-232 leaves as text.
    let below = w.below_list.get(&id(node)).copied();
    if below == Some(Below::Unspellable) {
        lose(w, node, None);
    }
    if top && kind(node) == NodeKind::Paragraph && below != Some(Below::Direct) {
        let first = content.split('\n').next().unwrap_or("");
        if crate::block::shapes::typed_frontmatter_opener(first.strip_suffix('\r').unwrap_or(first))
        {
            content.insert(0, ' ');
        }
    }
    emit_lines(w, prefix, &indent, &content);
}

fn heading<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    if int(node, "level").is_some_and(|level| level > MAX_HEADING_LEVEL) {
        lose(w, node, Some("level"));
    }
    let mark = heading_mark(node);
    let indent = " ".repeat(mark.len() + 1);
    text_leaf(w, node, prefix, flags, &format!("{mark} "), &indent);
}

pub(super) fn heading_mark(node: V<'_>) -> String {
    let level = int(node, "level").unwrap_or(1).clamp(1, MAX_HEADING_LEVEL);
    "=".repeat(usize::try_from(level).unwrap_or(1))
}

fn path_quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn is_bare_path(path: &str) -> bool {
    !path.is_empty()
        && !path
            .chars()
            .any(|c| matches!(c, ' ' | '#' | '@' | '}' | '"' | '\u{201C}'))
}

fn is_bare_value(value: &str) -> bool {
    !value.starts_with(['"', '\'']) && !value.chars().any(|c| matches!(c, ' ' | '\t' | '@' | '}'))
}

fn decoded_spelling(name: &str, spelling: &str) -> Option<Value> {
    crate::block::include::parse(&format!("{{{{ x @{name}:{spelling} }}}}"))?
        .options
        .get(name)
        .cloned()
}

fn include_option(name: &str, value: V<'_>, spelling: Option<&str>) -> String {
    if value.as_bool() == Some(true) {
        return format!("@{name}");
    }
    if let Some(sp) = spelling
        && decoded_spelling(name, sp) == Some(value.to_value())
    {
        return format!("@{name}:{sp}");
    }
    if let Some(items) = value.as_array() {
        let names: Vec<String> = items
            .iter()
            .filter_map(V::as_str)
            .map(|p| {
                p.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace(',', "\\,")
            })
            .collect();
        return format!("@{name}:\"{}\"", names.join(","));
    }
    let text = value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string);
    if text.is_empty() {
        return format!("@{name}");
    }
    if is_bare_value(&text) {
        format!("@{name}:{text}")
    } else {
        format!("@{name}:{}", path_quoted(&text))
    }
}

/// C2-W-058, C2-H-171: the one spelling of an include directive.
fn include_source(w: &Writer<'_>, node: V<'_>) -> String {
    let spelling = w.fact(node).and_then(|f| f.option_spelling.as_ref());
    include_spelled(node, spelling)
}

/// The spelling of an include directive with no source facts.
pub fn include_spelling<'t>(node: impl Into<V<'t>>) -> String {
    include_spelled(node.into(), None)
}

fn include_spelled(
    node: V<'_>,
    spelling: Option<&std::collections::BTreeMap<String, String>>,
) -> String {
    let mut parts = Vec::new();
    if let Some(section) = s(node, "section") {
        parts.push(format!("#{section}"));
    }
    let options = node.get("options");
    for (_, name, _, _) in crate::tables::INCLUDE_OPTIONS {
        if let Some(value) = options.and_then(|o| o.get(name)) {
            parts.push(include_option(
                name,
                value,
                spelling.and_then(|sp| sp.get(*name)).map(String::as_str),
            ));
        }
    }
    for entry in list(node, "invalid").unwrap_or_else(Arr::empty) {
        parts.push(entry.as_str().unwrap_or("").to_string());
    }
    let path = s(node, "path").unwrap_or("");
    // Alone and bare, `$name` is a snippet use.
    let snippet = parts.is_empty() && path.strip_prefix('$').is_some_and(crate::snippet::is_name);
    parts.insert(
        0,
        if is_bare_path(path) && !snippet {
            path.to_string()
        } else {
            path_quoted(path)
        },
    );
    format!("{{{{ {} }}}}", parts.join(" "))
}

/// C2-W-058: the field of `node` that its spelling `source` does not read back.
fn unread_field(node: V<'_>, source: &str) -> Option<&'static str> {
    let Some(parts) = crate::block::include::parse(source) else {
        return Some("invalid");
    };
    let options = node.get("options");
    for (_, name, _, _) in crate::tables::INCLUDE_OPTIONS {
        if parts.options.get(*name) != options.and_then(|o| o.get(name)).map(V::to_value).as_ref() {
            return Some("options");
        }
    }
    let invalid: Vec<&str> = list(node, "invalid")
        .unwrap_or_else(Arr::empty)
        .iter()
        .filter_map(V::as_str)
        .collect();
    (parts
        .invalid
        .iter()
        .map(String::as_str)
        .ne(invalid.iter().copied()))
    .then_some("invalid")
}

fn include<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    attribute_line(w, node, prefix, &BlockParts::default());
    let path = s(node, "path").unwrap_or("");
    if path.is_empty() || path.contains('\n') {
        lose(w, node, Some("path"));
    }
    let source = include_source(w, node);
    if let Some(field) = unread_field(node, &source) {
        lose(w, node, Some(field));
    }
    emit(w, prefix, &source);
    write_caption(w, caption(node), prefix, flags);
}

fn abbreviation_definition(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    attribute_line(w, node, prefix, &BlockParts::default());
    let original = s(node, "expansion").unwrap_or("");
    let expansion = original.replace('\n', " ");
    let kept = expansion.trim_end_matches([' ', '\t']);
    if kept.len() < original.len() || expansion != original {
        lose(w, node, Some("expansion"));
    }
    emit(
        w,
        prefix,
        &format!("*[{}]: {kept}", s(node, "key").unwrap_or("")),
    );
}

/// C2-W-159: `{$`, the name, the attributes as the parts of one block, `}: `
/// and the value on one line; a line break inside a supplied value is one space and reported.
fn snippet_definition<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    let block = super::attrs::brace_block(node, &BlockParts::default());
    let name = s(node, "name").unwrap_or("");
    let inner = block
        .strip_prefix('{')
        .and_then(|b| b.strip_suffix('}'))
        .unwrap_or("");
    let marker = if inner.is_empty() {
        format!("{{${name}}}: ")
    } else {
        format!("{{${name} {inner}}}: ")
    };
    w.lead = Some(w.lead.take().unwrap_or_else(|| prefix.to_string()) + &marker);
    let nodes = refs(children(node));
    escape_backtick_kind(w, &nodes);
    if let Some(authored) = w.authored_leaves.contents.get(&id(node)).cloned() {
        emit(w, prefix, &authored);
        return;
    }
    let mut content = write_content(w, &nodes, flags);
    // `SnippetLines` replaced the line breaks; an atom of a supplied tree may still hold a line feed.
    if content.contains('\n') {
        lose(w, node, None);
        content = content.replace("\\\n", " ").replace('\n', " ");
    }
    // C2-B-236: a marker with no value is text.
    if super::state::trim_end(&content).is_empty() {
        lose(w, node, None);
        content.clear();
    }
    emit(w, prefix, &content);
}

/// C2-I-079: a key of only spaces, tabs and line feeds folds to nothing.
fn lose_blank_key(w: &mut Writer<'_>, node: V<'_>) {
    if s(node, "key")
        .unwrap_or("")
        .chars()
        .all(|c| matches!(c, ' ' | '\t' | '\n'))
    {
        lose(w, node, Some("key"));
    }
}

fn definition_destination(href: &str) -> String {
    let b = href.as_bytes();
    let mut out = String::with_capacity(href.len());
    for (at, c) in href.char_indices() {
        if c == '\\' && b.get(at + 1).is_some_and(|n| b"()\\".contains(n)) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn link_definition(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    attribute_line(w, node, prefix, &BlockParts::default());
    lose_blank_key(w, node);
    let href = definition_destination(s(node, "href").unwrap_or(""));
    if href.is_empty() {
        super::state::lose_href(w, node);
    }
    let title = s(node, "tooltip").map_or(String::new(), |t| format!(" {}", quoted(t, false)));
    let gap = if href.is_empty() && title.is_empty() {
        ""
    } else {
        " "
    };
    let key = s(node, "key").unwrap_or("");
    // C2-I-078: a label that starts with a caret opens a footnote definition; the space folds away.
    let lead = grammar::label_padding(key, &grammar::DEFINITION_PADDING);
    let label = label_text(key);
    emit(w, prefix, &format!("[{lead}{label}]:{gap}{href}{title}"));
}

/// C2-W-024, C2-W-027: the blocks of a body behind its marker, the first on the marker line.
fn body<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    prefix: &str,
    flags: u32,
    mark: &str,
    width: usize,
    tight: bool,
) {
    let behind = lead_indent(w, prefix);
    w.lead = Some(w.lead.take().unwrap_or_else(|| prefix.to_string()) + mark);
    let inner = format!("{prefix}{}", " ".repeat(behind + width));
    write_blocks(w, children(node), &inner, flags, tight);
    if w.lead.is_none() {
        return;
    }
    // C2-W-057: an empty body is its marker and a comment, also where an extension gave way to an empty fallback.
    lose(w, node, None);
    let is_note = kind(node) == NodeKind::Footnote;
    emit(w, prefix, if is_note { "" } else { "%%" });
}

fn footnote<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    attribute_line(w, node, prefix, &BlockParts::default());
    lose_blank_key(w, node);
    let mark = format!("[^{}]: ", label_text(s(node, "key").unwrap_or("")));
    let width = if children(node)
        .first()
        .is_some_and(|c| kind(c) == NodeKind::DefinitionList)
    {
        mark.len()
    } else {
        2
    };
    body(w, node, prefix, flags, &mark, width, false);
}

fn list_item<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    prefix: &str,
    flags: u32,
    marker: &str,
    tight: bool,
) {
    let head = format!("{marker}{}", plain_block(node));
    let gap = grammar::marker_gap(marker);
    let task = task(node)
        .and_then(task_mark)
        .map_or(String::new(), |m| format!("[{m}] "));
    w.bare_dot_head = (marker == grammar::DOT).then(|| format!("{head}{gap}"));
    body(
        w,
        node,
        prefix,
        flags,
        &format!("{head}{gap}{task}"),
        marker.len() + gap.len(),
        tight,
    );
}

fn list_attributes(node: V<'_>, start: Option<&String>) -> String {
    let mut parts = BlockParts::default();
    if let Some(st) = start {
        parts.keys.push(("start".into(), st.clone()));
    }
    brace_block(node, &parts)
}

fn write_list<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    let items = children(node);
    if items.is_empty() {
        lose(w, node, None);
        return;
    }
    let ListMarkers { markers, start } = list_markers(w, node);
    let block = list_attributes(node, start.as_ref());
    if w.attribute_lines.prewritten == Some(id(node)) {
        w.attribute_lines.prewritten = None;
    } else if !block.is_empty() {
        emit(w, prefix, &block);
    }
    let tight = s(node, "spacing") != Some("loose");
    for (at, item) in items.iter().enumerate() {
        if at > 0 && !tight {
            emit(w, prefix, "");
        }
        list_item(
            w,
            item,
            prefix,
            flags,
            markers.get(at).map_or("-", String::as_str),
            tight,
        );
    }
}

/// The term that `node`, a definition list, is written with first, where no description stands above it.
fn opening_term(node: V<'_>) -> Option<V<'_>> {
    children(node)
        .iter()
        .find(|entry| match kind(*entry) {
            NodeKind::DefinitionTerm => !is_blank_content(children(*entry)),
            other => other == NodeKind::DefinitionDescription,
        })
        .filter(|entry| kind(*entry) == NodeKind::DefinitionTerm)
}

fn definition_list<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    if children(node).is_empty() {
        lose(w, node, None);
        return;
    }
    attribute_line(w, node, prefix, &BlockParts::default());
    w.attribute_lines.opening_term = opening_term(node).map(id);
    // C2-B-067, C2-B-229: opened on a marker line, its entries stand at its own column, past a lead wider than the
    // body column such as a task box.
    let inner = format!("{prefix}{}", " ".repeat(lead_indent(w, prefix)));
    write_siblings(w, children(node), &inner, flags, Layout::Entries);
    lose_unread_entries(w, node);
}

/// A block between an opener and a closer of one colon run. C2-W-032: an empty body is one blank line.
fn fenced<'t>(
    w: &mut Writer<'t>,
    node: V<'_>,
    prefix: &str,
    opener: &str,
    blank_when_empty: bool,
    write: &mut dyn FnMut(&mut Writer<'t>),
) {
    let run = colon_run(w, node);
    emit(w, prefix, &format!("{run}{opener}"));
    let mark = w.lines.len();
    write(w);
    if w.lines.len() == mark && blank_when_empty {
        emit(w, prefix, "");
    }
    if !w.open_colons.contains(&id(node)) {
        emit(w, prefix, &run);
    }
}

fn title_tail<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    let title = list(node, "title").map(|t| {
        if let Some(authored) = w.authored_leaves.contents.get(&id(node)) {
            return authored.clone();
        }
        let nodes = refs(t);
        escape_backtick_kind(w, &nodes);
        write_title(w, &nodes, flags)
    });
    let mut spelled = title.as_deref().map_or(String::new(), title_quotes);
    space_before_closer(&mut spelled, list(node, "title"));
    opener_tail(w, node, title.as_deref(), &spelled)
}

/// C2-W-040: a double quote the title reader would take as the closing one takes a backslash.
/// Markup such as a link title or an attribute value writes it bare; an escaped one stays.
pub(super) fn title_quotes(spelled: &str) -> String {
    let mut out = String::with_capacity(spelled.len());
    let mut escaped = false;
    for c in spelled.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// C2-W-039: the name of a plain div is its first class, where that class can be a name with no other meaning.
pub(super) fn div_name<'n>(w: &Writer<'_>, node: V<'n>) -> Option<&'n str> {
    let first = classes(node).into_iter().next()?;
    if !is_name(first) || div_kind(first).is_some() {
        return None;
    }
    w.allows_div_name(node, first).then_some(first)
}

fn skip_first() -> BlockParts {
    BlockParts {
        skip_classes: vec![0],
        ..BlockParts::default()
    }
}

fn div<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    let count = classes(node).len();
    if uses_hard_break_opener(w, node) {
        if let Some(edges) = &mut w.boundaries {
            edges.record_hard_break_opener(node);
        }
        let parts = BlockParts {
            skip_classes: vec![count.saturating_sub(1)],
            ..BlockParts::default()
        };
        attribute_line(w, node, prefix, &parts);
        fenced(w, node, prefix, " \\", true, &mut |w| {
            write_blocks(w, children(node), prefix, flags | BARE_BREAKS, false);
        });
        return;
    }
    let named = div_name(w, node);
    let name = if w.attribute_lines.prewritten == Some(id(node))
        && named.is_some()
        && brace_block(node, &skip_first()).is_empty()
    {
        None
    } else {
        named
    };
    let parts = if name.is_some() {
        skip_first()
    } else {
        BlockParts::default()
    };
    attribute_line(w, node, prefix, &parts);
    if name == Some("tabs") {
        super::extension::reserve_tab_members(w, node);
    }
    let opener = name.map_or(String::new(), |n| format!(" {n}")) + &title_tail(w, node, flags);
    let flags = flags | super::claim_lines::class_breaks(node);
    fenced(w, node, prefix, &opener, true, &mut |w| {
        write_blocks(w, children(node), prefix, flags, false);
    });
}

fn named_div<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    attribute_line(w, node, prefix, &BlockParts::default());
    if kind(node) == NodeKind::Directive && has(node, "tocTarget") {
        lose(w, node, Some("tocTarget"));
    }
    let opener = format!(
        " {}{}",
        s(node, "kind").unwrap_or(""),
        title_tail(w, node, flags)
    );
    fenced(w, node, prefix, &opener, true, &mut |w| {
        write_blocks(w, children(node), prefix, flags, false);
    });
}

mod captions;
use captions::write_caption;
mod quote;
use quote::block_quote;

fn trailing_comments(nodes: Arr<'_>) -> usize {
    nodes
        .iter()
        .rev()
        .take_while(|n| kind(n) == NodeKind::Comment)
        .count()
}

pub(super) fn has_caption(node: V<'_>) -> bool {
    written_caption(node).is_some_and(|cap| !children(cap).is_empty())
}

fn figure_group<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    if flags & IN_FIGURE_GROUP != 0 {
        lose(w, node, None);
    }
    attribute_line(w, node, prefix, &BlockParts::default());
    let kids = children(node);
    let cap = caption(node);
    let after = if has_caption(node) {
        trailing_comments(kids)
    } else {
        0
    };
    let split = kids.len() - after;
    let (inside, late) = (kids.slice(0, split).unwrap_or(kids), kids.from(split));
    fenced(w, node, prefix, " figure", true, &mut |w| {
        write_blocks(w, inside, prefix, flags | IN_FIGURE_GROUP, false);
    });
    for c in late {
        comment(w, c, prefix);
    }
    write_caption(w, cap, prefix, flags);
}

/// C2-W-059, C2-A-082: a code block with a caption, the comments behind it, then the caption.
fn captioned_code<'t>(
    w: &mut Writer<'t>,
    nodes: Arr<'t>,
    at: usize,
    prefix: &str,
    flags: u32,
) -> usize {
    let Some(node) = nodes.get(at) else { return at };
    if kind(node) == NodeKind::BlockExtension {
        if !extension_source(w, node, prefix) {
            lose_to_fallback(w, node);
            if let Some(code) = claimed_fence(node) {
                code_block(w, code, prefix);
            }
        }
    } else {
        code_block(w, node, prefix);
    }
    let mut last = at;
    while let Some(next) = nodes.get(last + 1) {
        if kind(next) != NodeKind::Comment || s(next, "form") != Some("line") {
            break;
        }
        comment(w, next, prefix);
        last += 1;
    }
    write_caption(w, written_caption(node), prefix, flags);
    last
}

fn line_block<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    attribute_line(w, node, prefix, &BlockParts::default());
    fenced(w, node, prefix, " |", false, &mut |w| {
        w.sources.in_line_block = true;
        for line in children(node) {
            if kind(line) == NodeKind::Comment {
                comment(w, line, prefix);
                continue;
            }
            let kids = children(line);
            let content = super::node::line_inlines(kids);
            let written = w
                .authored_leaves
                .contents
                .get(&id(line))
                .cloned()
                .unwrap_or_else(|| line_content(w, &refs(content), flags | BARE_BREAKS));
            emit_lines(w, prefix, "", &written);
            for comment in kids.iter().skip(content.len()) {
                // C2-B-024: a lazy line joins the line above it, so it cannot stand for a line of its own.
                if written.is_empty() {
                    lose(w, comment, None);
                } else {
                    lazy_comment(w, comment, prefix);
                }
            }
        }
        w.sources.in_line_block = false;
    });
}

fn lazy_comment(w: &mut Writer<'_>, node: V<'_>, prefix: &str) {
    if prefix.is_empty() {
        lose(w, node, None);
        return;
    }
    let line = line_comment_text(w, node, text(node));
    emit(w, "", &line);
}

/// Whether nothing is written for `node`: a node without content, or small caps of such.
fn is_left_out(node: V<'_>) -> bool {
    let caps = kind(node) == NodeKind::SmallCaps && children(node).iter().all(is_left_out);
    caps || writes_nothing(node) || empty_wrapper(node)
}

fn line_content<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32) -> String {
    escape_backtick_kind(w, nodes);
    let (nodes, cut) = nodes.split_at(line_nodes(nodes).len());
    if !cut.is_empty() {
        // Only for the losses it records: nothing of these nodes stands in the source.
        let _ = write_inlines(w, cut, flags);
    }
    let end = nodes.iter().rposition(|node| !is_left_out(*node));
    match end.and_then(|at| nodes.split_at_checked(at)) {
        Some((head, [last, rest @ ..])) if kind(last) == NodeKind::HardBreak => {
            let head = write_inlines(w, head, flags);
            format!("{head}\\{}", write_inlines(w, rest, flags))
        }
        _ => write_content(w, nodes, flags),
    }
}

fn children_only<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    lose(w, node, None);
    let kids = list(node, "fallback").unwrap_or_else(|| children(node));
    write_blocks(w, kids, prefix, flags, false);
}

/// C2-X-025: whether a matcher of `form` can claim `name`.
fn is_leaf_source(node: V<'_>) -> bool {
    node.get("source").and_then(|src| s(src, "form")) == Some("leaf")
}

fn extension_spelling(w: &Writer<'_>, node: V<'_>) -> Option<String> {
    let spelling = super::lint_marks::extension_spelling(w, node)?;
    Some(if is_leaf_source(node) {
        format!("{}{}\n", spelling.trim_end(), plain_block(node))
    } else {
        spelling
    })
}

pub(super) fn claimed_fence(node: V<'_>) -> Option<V<'_>> {
    if kind(node) != NodeKind::BlockExtension {
        return None;
    }
    let claimed = node.get("source").map_or_else(
        || list(node, "children").is_none_or(Arr::is_empty) && node.get("slots").is_none(),
        |source| s(source, "form") == Some("fence"),
    );
    if !claimed {
        return None;
    }
    let fallback = list(node, "fallback")?;
    let code = fallback.get(0)?;
    (fallback.len() == 1 && kind(code) == NodeKind::CodeBlock && caption(code).is_some())
        .then_some(code)
}

/// The caption that is written below `node`.
pub(super) fn written_caption(node: V<'_>) -> Option<V<'_>> {
    caption(node).or_else(|| claimed_fence(node).and_then(caption))
}

fn extension_source(w: &mut Writer<'_>, node: V<'_>, prefix: &str) -> bool {
    if let Some(spelling) = extension_spelling(w, node)
        && super::extension::canonical_body(node, &w.scope())
        && source_form_reads_back(w, node, &spelling)
    {
        if !is_leaf_source(node) {
            attribute_line(w, node, prefix, &BlockParts::default());
        }
        for line in spelling.trim_end().split('\n') {
            emit(w, prefix, line);
        }
        return true;
    }
    false
}

fn block_extension<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    if extension_source(w, node, prefix) {
        write_caption(w, written_caption(node), prefix, flags);
        return;
    }
    lose_to_fallback(w, node);
    write_blocks(
        w,
        list(node, "fallback").unwrap_or_else(Arr::empty),
        prefix,
        flags,
        false,
    );
}

fn source_form_reads_back(w: &mut Writer<'_>, node: V<'_>, spelling: &str) -> bool {
    let attrs = if is_leaf_source(node) {
        String::new()
    } else {
        plain_block(node)
    };
    let probe = if attrs.is_empty() {
        spelling.to_string()
    } else {
        format!("{attrs}\n{spelling}")
    };
    let chunk = super::check::Chunk::new(probe);
    let parsed = children(chunk.parse(w)).first();
    let mut expected = node.to_value();
    if let Some(code) = expected
        .pointer_mut("/fallback/0")
        .and_then(Value::as_object_mut)
    {
        code.remove("caption");
    }
    let expected = V::Json(&expected);
    parsed.is_some_and(|parsed| {
        super::extension::is_read_back_claimed(w, expected, parsed)
            || super::extension::core_of_source(w, expected, parsed).is_some()
    })
}

fn write_block<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    match kind(node) {
        NodeKind::Paragraph => paragraph(w, node, prefix, flags),
        NodeKind::Heading => heading(w, node, prefix, flags),
        NodeKind::ThematicBreak => {
            attribute_line(w, node, prefix, &BlockParts::default());
            emit(w, prefix, "***");
        }
        NodeKind::CodeBlock => {
            code_block(w, node, prefix);
            write_caption(w, caption(node), prefix, flags);
        }
        NodeKind::Table => {
            write_table(w, node, prefix, flags);
            write_caption(w, caption(node), prefix, flags);
        }
        NodeKind::RawBlock => code_block(w, node, prefix),
        NodeKind::Comment => comment(w, node, prefix),
        NodeKind::Frontmatter => frontmatter(w, node, prefix),
        NodeKind::Include => include(w, node, prefix, flags),
        NodeKind::LinkReferenceDefinition => link_definition(w, node, prefix),
        NodeKind::AbbreviationDef => abbreviation_definition(w, node, prefix),
        _ => container_block(w, node, prefix, flags),
    }
}

/// C2-W-159: a paragraph whose only child is an inline use reads as a block use,
/// so it is written as one and reported.
fn paragraph<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    let kids = children(node);
    let only_use = kids.len() == 1
        && kids
            .first()
            .is_some_and(|c| kind(c) == NodeKind::SnippetUse);
    if only_use && super::node::attrs(node).is_none() && caption(node).is_none() {
        lose(w, node, None);
        let name = kids.first().and_then(|c| s(c, "name")).unwrap_or("");
        emit(w, prefix, &crate::snippet::spelling(name));
        return;
    }
    text_leaf(w, node, prefix, flags, "", "");
    write_caption(w, caption(node), prefix, flags);
}

fn container_block<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    match kind(node) {
        NodeKind::SnippetDefinition => snippet_definition(w, node, prefix, flags),
        NodeKind::SnippetUse => emit(
            w,
            prefix,
            &crate::snippet::spelling(s(node, "name").unwrap_or("")),
        ),
        NodeKind::Footnote => footnote(w, node, prefix, flags),
        NodeKind::List => write_list(w, node, prefix, flags),
        NodeKind::DefinitionTerm => text_leaf(w, node, prefix, flags, ":: ", "   "),
        NodeKind::DefinitionDescription => body(w, node, prefix, flags, ": ", 2, false),
        NodeKind::DefinitionList => definition_list(w, node, prefix, flags),
        NodeKind::BlockQuote => block_quote(w, node, prefix, flags),
        NodeKind::Div => div(w, node, prefix, flags),
        NodeKind::Admonition | NodeKind::Directive => named_div(w, node, prefix, flags),
        NodeKind::FigureGroup => figure_group(w, node, prefix, flags),
        NodeKind::LineBlock => line_block(w, node, prefix, flags),
        NodeKind::BlockExtension => block_extension(w, node, prefix, flags),
        NodeKind::LeafExtension => super::leaf::leaf_extension(w, node, prefix, flags),
        // No wildcard: a node type added to the schema fails this match until the writer places it.
        NodeKind::Abbreviation
        | NodeKind::AbbreviationDef
        | NodeKind::Autolink
        | NodeKind::Caption
        | NodeKind::CaptionNumber
        | NodeKind::CellParagraph
        | NodeKind::Citation
        | NodeKind::CitationDefinition
        | NodeKind::CitationGroup
        | NodeKind::Code
        | NodeKind::CodeBlock
        | NodeKind::Comment
        | NodeKind::CriticComment
        | NodeKind::Delete
        | NodeKind::Document
        | NodeKind::Emphasis
        | NodeKind::FootnoteRef
        | NodeKind::Frontmatter
        | NodeKind::HardBreak
        | NodeKind::Heading
        | NodeKind::Highlight
        | NodeKind::Image
        | NodeKind::Include
        | NodeKind::InlineExtension
        | NodeKind::InlineFootnote
        | NodeKind::Insert
        | NodeKind::Line
        | NodeKind::Link
        | NodeKind::LinkReferenceDefinition
        | NodeKind::ListItem
        | NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::Mention
        | NodeKind::NonBreakingSpace
        | NodeKind::Paragraph
        | NodeKind::RawBlock
        | NodeKind::RawInline
        | NodeKind::Ruby
        | NodeKind::RubyPair
        | NodeKind::Section
        | NodeKind::SmallCaps
        | NodeKind::SmartPunctuation
        | NodeKind::SoftBreak
        | NodeKind::Span
        | NodeKind::Strike
        | NodeKind::Strong
        | NodeKind::Subscript
        | NodeKind::Superscript
        | NodeKind::Symbol
        | NodeKind::Table
        | NodeKind::TableBody
        | NodeKind::TableCell
        | NodeKind::TableColumn
        | NodeKind::TableFoot
        | NodeKind::TableHead
        | NodeKind::TableRow
        | NodeKind::Tag
        | NodeKind::Text
        | NodeKind::ThematicBreak
        | NodeKind::Underline
        | NodeKind::Xref
        | NodeKind::Unknown => children_only(w, node, prefix, flags),
    }
}

fn lazy_container(kind: NodeKind) -> bool {
    kind == NodeKind::BlockQuote || grammar::open_unfenced(kind)
}

/// Whether a comment-only line directly below `node` would be read into it.
fn takes_line_below(w: &Writer<'_>, node: V<'_>) -> bool {
    let t = kind(node);
    if grammar::comment_below(t) || has_caption(node) || raw_text::is_text(node) {
        return true;
    }
    if !lazy_container(t) || is_fenced(w, node) {
        return false;
    }
    if t == NodeKind::BlockQuote {
        return true;
    }
    children(node)
        .last()
        .is_some_and(|l| takes_line_below(w, l))
}

fn is_open_container(w: &Writer<'_>, node: V<'_>) -> bool {
    grammar::open_unfenced(kind(node)) && !is_fenced(w, node)
}

/// The fence that ends the open container `node`, with the colon containers between them in `colons`. A colon
/// container counts only below an open container, whose unowned comment line ends its fence (C2-W-123).
fn last_fence<'t>(
    w: &Writer<'_>,
    node: N<'t>,
    mut colons: Option<&mut Vec<usize>>,
) -> Option<N<'t>> {
    let mut at = node;
    loop {
        let open = is_open_container(w, at);
        if !open && (id(at) == id(node) || !is_open_colon(w, at)) {
            break;
        }
        if !open && let Some(colons) = colons.as_deref_mut() {
            colons.push(id(at));
        }
        at = children(at).last()?;
    }
    // A caption line stands below the closer, so the fence is not the last line.
    if has_caption(at) || raw_text::is_text(at) {
        return None;
    }
    (matches!(kind(at), NodeKind::CodeBlock | NodeKind::RawBlock)
        || (kind(at) == NodeKind::Comment && s(at, "form") == Some("block")))
    .then_some(at)
}

fn is_open_colon(w: &Writer<'_>, node: V<'_>) -> bool {
    !has_caption(node)
        && (matches!(
            kind(node),
            NodeKind::Div | NodeKind::Admonition | NodeKind::LineBlock
        ) || (kind(node) == NodeKind::BlockQuote && is_fenced(w, node)))
}

fn is_comment_line(node: Option<V<'_>>) -> bool {
    node.is_some_and(|n| kind(n) == NodeKind::Comment && s(n, "form") != Some("block"))
}

/// The index of the first block behind `at` that is no comment line, or `nodes.len()`.
pub fn comment_lines_end(nodes: Arr<'_>, at: usize) -> usize {
    let mut next = at + 1;
    while is_comment_line(nodes.get(next)) {
        next += 1;
    }
    next
}

fn is_region_marker(node: V<'_>) -> bool {
    kind(node) == NodeKind::Comment
        && s(node, "form") == Some("line")
        && crate::include::lines::is_carve_region_marker(&format!("%% {}", text(node)))
}

/// C2-B-138: whether the open container `before` reads in the comment line `node` below it.
fn is_read_into(w: &Writer<'_>, before: V<'_>, node: V<'_>) -> bool {
    is_open_container(w, before)
        && is_comment_line(Some(node))
        && !is_region_marker(node)
        && last_fence(w, before, None).is_none()
}

fn blank_lines_before_comment(w: &mut Writer<'_>, before: V<'_>, node: V<'_>) -> usize {
    if is_read_into(w, before, node) {
        lose(w, node, None);
        w.read_comments.insert(id(node));
    } else if is_comment_line(Some(node))
        && !is_region_marker(node)
        && w.read_comments.contains(&id(before))
        && w.is_lost(before)
    {
        // C2-B-137: a comment line directly below one the container above read in is read into it as well.
        lose(w, node, None);
        w.read_comments.insert(id(node));
    }
    comment_blank_lines(w, before, node)
}

/// C2-W-059: the blank lines before the comment `node`, which follows `before`, without reporting anything.
fn comment_blank_lines(w: &Writer<'_>, before: V<'_>, node: V<'_>) -> usize {
    if kind(before) == NodeKind::CodeBlock
        && has_caption(before)
        && kind(node) == NodeKind::Comment
        && s(node, "form") == Some("line")
    {
        return 0;
    }
    // C2-W-123, C2-W-034: a region marker closes the container itself and stands one blank line below it.
    if is_region_marker(node) && is_open_container(w, before) {
        return 1;
    }
    // C2-B-138: the line stays in the container, unless it ends a fence that the container ends with.
    if is_comment_line(Some(node)) && is_open_container(w, before) {
        return usize::from(last_fence(w, before, None).is_none());
    }
    usize::from(takes_line_below(w, before) || w.form(node) > 0)
}

pub fn following_attributes(w: &Writer<'_>, node: Option<V<'_>>) -> String {
    let Some(node) = node else {
        return String::new();
    };
    match kind(node) {
        // C2-W-117: no attribute line stands between the entries of a description list.
        NodeKind::DefinitionTerm => String::new(),
        NodeKind::List => list_attributes(node, list_markers(w, node).start.as_ref()),
        NodeKind::Div => {
            let count = classes(node).len();
            if uses_hard_break_opener(w, node) {
                return brace_block(
                    node,
                    &BlockParts {
                        skip_classes: vec![count.saturating_sub(1)],
                        ..BlockParts::default()
                    },
                );
            }
            let name = div_name(w, node);
            let block = brace_block(
                node,
                &if name.is_some() {
                    skip_first()
                } else {
                    BlockParts::default()
                },
            );
            if block.is_empty() && name.is_some() {
                plain_block(node)
            } else {
                block
            }
        }
        NodeKind::Table => {
            let a = table_attribute(w, node);
            if a.is_empty() {
                "{footer-rows=0}".into()
            } else {
                a
            }
        }
        _ => plain_block(node),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Blocks,
    TightItem,
    Entries,
}

/// C2-W-017, C2-W-018, C2-W-028, C2-W-059: the blank lines between `before` and the block `node` below it.
pub fn blank_lines_between(
    w: &mut Writer<'_>,
    before: V<'_>,
    list_before: Option<V<'_>>,
    node: V<'_>,
    nested: bool,
) -> usize {
    if kind(node) == NodeKind::Comment {
        return blank_lines_before_comment(w, before, node);
    }
    if w.below_list.get(&id(node)) == Some(&Below::Direct) {
        return 0;
    }
    if let Some(l) = list_before {
        if same_list_kind(l, node) {
            return LIST_BOUNDARY_BLANKS;
        }
        if ordered_style_pair(l, node) {
            // The next list's attribute line would be a lazy line of the open paragraph above it (C2-B-024).
            let attrs = list_attributes(node, list_markers(w, node).start.as_ref());
            return usize::from(!attrs.is_empty() && takes_line_below(w, l));
        }
    }
    usize::from(!nested)
}

/// C2-W-154, C2-W-005: whether a column-0 line written directly below `node` fails to stand there as text: it is a lazy
/// line of the block `node` ends in, or a blank line before the comment lines `node` ends with still separates it.
fn leaves_no_direct_line(w: &Writer<'_>, node: V<'_>) -> bool {
    takes_lazy_line(w, node) || blank_among_end_comments(w, node)
}

/// C2-B-137: whether a blank line stands before or among the comment lines `node` ends with, at any depth.
fn blank_among_end_comments(w: &Writer<'_>, node: V<'_>) -> bool {
    let mut at = node;
    while lazy_container(kind(at)) && !has_colon_run(w, at) {
        let kids = children(at);
        let Some(last) = kids.iter().rev().find(|k| !is_comment_line(Some(*k))) else {
            return false;
        };
        let mut prev = last;
        for next in kids.iter().skip_while(|k| id(*k) != id(last)).skip(1) {
            if comment_blank_lines(w, prev, next) > 0 {
                return true;
            }
            prev = next;
        }
        at = last;
    }
    false
}

/// Whether a column-0 line directly below `node` would be a lazy line of a block in it (C2-B-024).
fn takes_lazy_line(w: &Writer<'_>, node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Paragraph => true,
        NodeKind::RawBlock => raw_text::is_text(node),
        _ if is_open_container(w, node)
            || (kind(node) == NodeKind::BlockQuote && !is_fenced(w, node)) =>
        {
            // C2-B-137: a trailing line comment opens and closes nothing. The last
            // substantive child still decides whether the container takes a lazy line.
            children(node)
                .iter()
                .rev()
                .find(|last| !is_comment_line(Some(*last)))
                .is_some_and(|last| takes_lazy_line(w, last))
        }
        _ => false,
    }
}

/// Whether the first line of a paragraph, an em dash node with a format name behind it, reads as a typed opener.
fn starts_typed_opener(node: V<'_>) -> bool {
    let kids = children(node);
    if !kids.first().is_some_and(|k| {
        kind(k) == NodeKind::SmartPunctuation && s(k, "source") == Some(grammar::FRONTMATTER)
    }) {
        return false;
    }
    let mut line = String::from(grammar::FRONTMATTER);
    for k in kids.iter().skip(1) {
        match kind(k) {
            NodeKind::SoftBreak | NodeKind::HardBreak => break,
            NodeKind::Text => line.push_str(text(k).split('\n').next().unwrap_or("")),
            _ => return false,
        }
    }
    crate::block::shapes::typed_frontmatter_opener(&line)
}

/// A paragraph without attributes whose first line would read as a typed opener (C2-W-154).
pub fn typed_opener_paragraph(node: V<'_>) -> bool {
    kind(node) == NodeKind::Paragraph && !has(node, "attrs") && starts_typed_opener(node)
}

/// C2-W-154, C2-W-155: the spelling of each top-level paragraph without attributes whose first line would read as a
/// typed opener, directly after a list, footnote or description list, and the top-level blocks written one space in
/// for it. Directly below a container whose last block takes no lazy line the opener closes it (C2-B-026, C2-B-232).
pub fn below_list(
    w: &Writer<'_>,
    nodes: Arr<'_>,
) -> (
    crate::hash::AddrMap<usize, Below>,
    crate::hash::AddrMap<usize, bool>,
) {
    let mut out = crate::hash::AddrMap::default();
    let mut indented = crate::hash::AddrMap::default();
    let above = top_predecessors(w, nodes);
    for at in 1..nodes.len() {
        let (Some(before), Some(node)) = (
            above.get(at).copied().flatten().and_then(|i| nodes.get(i)),
            nodes.get(at),
        ) else {
            continue;
        };
        if !matches!(
            kind(before),
            NodeKind::List | NodeKind::Footnote | NodeKind::DefinitionList
        ) || !typed_opener_paragraph(node)
        {
            continue;
        }
        let below = if !leaves_no_direct_line(w, before) {
            // The opener closes the container only on the line directly below it; below a comment line it opens a
            // metadata block (C2-B-232), and indented it joins the item.
            if above.get(at) == Some(&Some(at - 1)) {
                Below::Direct
            } else {
                Below::Unspellable
            }
        } else if kind(before) == NodeKind::Footnote {
            Below::Unspellable
        } else if let Some(run) = indent_run(w, nodes, &above, at) {
            indented.extend(run);
            Below::Indent
        } else {
            Below::Unspellable
        };
        out.insert(id(node), below);
    }
    (out, indented)
}

/// C2-B-137: per top-level block, the index of the block above it that the reader does not pass over. A comment line
/// below an open container closes nothing, unless it is a region marker or ends the container's fence (C2-W-123).
fn top_predecessors(w: &Writer<'_>, nodes: Arr<'_>) -> Vec<Option<usize>> {
    let mut above = Vec::with_capacity(nodes.len());
    let mut last: Option<usize> = None;
    for (at, node) in nodes.iter().enumerate() {
        above.push(last);
        let passed = is_comment_line(Some(node))
            && !is_region_marker(node)
            && last
                .and_then(|i| nodes.get(i))
                .is_some_and(|l| is_open_container(w, l) && last_fence(w, l, None).is_none());
        if !passed {
            last = Some(at);
        }
    }
    above
}

/// The smallest departure that keeps a block written one space in out of the open container directly above it
/// (C2-W-005, C2-W-155).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Departure {
    /// Its attribute line stands at column 0 and closes the container (C2-B-097).
    AttributeLine,
    /// The container is written one space in as well.
    IndentAbove,
}

/// C2-W-155: the departures in the order the clause takes them.
const DEPARTURES: [Departure; 2] = [Departure::AttributeLine, Departure::IndentAbove];

/// C2-W-155: the run of top-level blocks written one space in, upward from the block above the paragraph at `at`, each
/// with whether its attribute line stays at column 0. None where the run reaches a footnote, which has no indented
/// spelling. A comment line the reader passes over stays at column 0 and is no part of the run (C2-B-137).
fn indent_run(
    w: &Writer<'_>,
    nodes: Arr<'_>,
    above: &[Option<usize>],
    at: usize,
) -> Option<Vec<(usize, bool)>> {
    let mut run = Vec::new();
    let mut at = above.get(at).copied().flatten()?;
    loop {
        let node = nodes.get(at)?;
        let Some(over) = above
            .get(at)
            .copied()
            .flatten()
            .and_then(|i| nodes.get(i))
            .filter(|a| {
                matches!(
                    kind(a),
                    NodeKind::List | NodeKind::DefinitionList | NodeKind::Footnote
                )
            })
        else {
            run.push((id(node), false));
            return Some(run);
        };
        let departure = DEPARTURES.into_iter().find(|d| match d {
            Departure::AttributeLine => has_attribute_line(w, node),
            Departure::IndentAbove => kind(over) != NodeKind::Footnote,
        })?;
        run.push((id(node), departure == Departure::AttributeLine));
        if departure == Departure::AttributeLine {
            return Some(run);
        }
        at = above.get(at).copied().flatten()?;
    }
}

/// Whether the list or description list `node` is written with an attribute line above its first line.
fn has_attribute_line(w: &Writer<'_>, node: V<'_>) -> bool {
    if kind(node) == NodeKind::List {
        !list_attributes(node, list_markers(w, node).start.as_ref()).is_empty()
    } else {
        !brace_block(node, &BlockParts::default()).is_empty()
    }
}

fn is_nested_list(w: &Writer<'_>, before: V<'_>, node: V<'_>, at: usize) -> bool {
    if at != 1 || kind(node) != NodeKind::List || kind(before) != NodeKind::Paragraph {
        return false;
    }
    let marker = marker(node);
    if marker.and_then(|m| s(m, "kind")) == Some("ordered")
        && marker.and_then(marker_start).unwrap_or(1) != 1
    {
        return false;
    }
    list_attributes(node, list_markers(w, node).start.as_ref()).is_empty()
}

fn mark_fence_before_comment(w: &mut Writer<'_>, node: V<'_>, next: Option<V<'_>>) {
    if !is_comment_line(next) || next.is_some_and(is_region_marker) || !is_open_container(w, node) {
        return;
    }
    let mut colons = Vec::new();
    if let Some(fence) = last_fence(w, node, Some(&mut colons)) {
        w.forms.insert(id(fence), 1);
        w.open_colons.extend(colons);
    }
}

fn before_sibling<'t>(
    w: &mut Writer<'t>,
    nodes: Arr<'t>,
    at: usize,
    (before, following): (Option<N<'t>>, Option<V<'t>>),
    list_before: Option<N<'t>>,
    prefix: &str,
    layout: Layout,
) {
    let Some(node) = nodes.get(at) else { return };
    let attributes = match before {
        Some(b)
            if is_comment_line(Some(node))
                && is_open_container(w, b)
                && w.attribute_lines.prewritten != following.map(id) =>
        {
            following_attributes(w, following)
        }
        _ => String::new(),
    };
    if let Some(b) = before {
        let nested = layout == Layout::Entries
            || (layout == Layout::TightItem && is_nested_list(w, b, node, at));
        let blanks = if !attributes.is_empty() {
            1
        } else if w.attribute_lines.prewritten == Some(id(node)) {
            0
        } else {
            blank_lines_between(w, b, list_before, node, nested)
        };
        for _ in 0..blanks {
            emit(w, prefix, "");
        }
    }
    if let (false, Some(f)) = (attributes.is_empty(), following) {
        emit(w, prefix, &attributes);
        w.attribute_lines.prewritten = Some(id(f));
    }
}

fn write_siblings<'t>(
    w: &mut Writer<'t>,
    nodes: Arr<'t>,
    prefix: &str,
    flags: u32,
    layout: Layout,
) {
    let mut before: Option<N<'t>> = None;
    let mut list_before: Option<N<'t>> = None;
    // Kept across a run of comment lines, which is walked once rather than once per comment.
    let mut after = 0;
    let mut at = 0;
    while let Some(node) = nodes.get(at) {
        let start = w.lines.len();
        if after <= at {
            after = comment_lines_end(nodes, at);
        }
        before_sibling(
            w,
            nodes,
            at,
            (before, nodes.get(after)),
            list_before,
            prefix,
            layout,
        );
        mark_fence_before_comment(w, node, nodes.get(at + 1));
        let written = w.lines.len();
        if matches!(kind(node), NodeKind::CodeBlock | NodeKind::BlockExtension)
            && written_caption(node).is_some()
        {
            at = captioned_code(w, nodes, at, prefix, flags);
        } else if let Some(&column_0) = w.indented.get(&id(node)) {
            // C2-W-155: one space in; an attribute line at column 0 closes the container above. C2-W-122: one written
            // above a comment line already stands there.
            let prewritten = w.attribute_lines.prewritten == Some(id(node));
            write_block(w, node, &format!("{prefix} "), flags);
            if column_0
                && !prewritten
                && let Some(line) = w.lines.get_mut(written)
            {
                line.remove(0);
            }
        } else {
            write_block(w, node, prefix, flags);
        }
        at += 1;
        if w.lines.len() == written {
            // C2-W-029: a block that writes nothing leaves no blank line behind.
            w.lines.truncate(start);
            continue;
        }
        before = Some(node);
        if kind(node) != NodeKind::Comment {
            list_before = Some(node);
        }
    }
}

/// Writes sibling blocks with the blank lines between them (C2-W-018).
pub fn write_blocks<'t>(w: &mut Writer<'t>, nodes: Arr<'t>, prefix: &str, flags: u32, tight: bool) {
    let outer = std::mem::replace(&mut w.sources.settling, true);
    write_siblings(
        w,
        nodes,
        prefix,
        flags,
        if tight {
            Layout::TightItem
        } else {
            Layout::Blocks
        },
    );
    w.sources.settling = outer;
}

#[cfg(test)]
mod columns_test {
    use super::{columns, columns_past};

    #[test]
    fn a_shared_prefix_keeps_the_column_difference() {
        let parts = ["", " ", "> ", ">", "\t", "é", "a\t", "[^é]: ", "    "];
        for a in parts {
            for b in parts {
                for c in parts {
                    for (line, prefix) in [
                        (format!("{a}{b}{c}"), a.to_string()),
                        (format!("{a}{b}{c}"), format!("{a}{b}")),
                        (format!("{a}{b}"), format!("{a}{c}")),
                    ] {
                        assert_eq!(
                            columns_past(&line, &prefix),
                            columns(&line).saturating_sub(columns(&prefix)),
                            "{line:?} {prefix:?}"
                        );
                    }
                }
            }
        }
    }
}
