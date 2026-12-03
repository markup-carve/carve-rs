//! GFM source forms that Comrak's HTML no longer carries (carve#7070).

use crate::import::value::{Value, obj};
use comrak::nodes::{Node, NodeValue, Sourcepos};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};

type MediaQueues = HashMap<(String, String, String), VecDeque<usize>>;

#[derive(Default)]
pub(super) struct Evidence {
    media: Vec<Media>,
    definitions: Vec<Definition>,
    pub(super) notes: Vec<(String, String)>,
    /// Every definition the scan reads, duplicates included: its line, the column of
    /// its `[`, and its decoded destination (carve#7059).
    pub(super) assessed: Vec<(usize, usize, String)>,
}

#[derive(Clone)]
struct Media {
    kind: &'static str,
    href: String,
    label: String,
    key: Option<String>,
    /// Definition key before escapes needed to spell brackets in Carve.
    plain_key: Option<String>,
    form: Option<&'static str>,
    autolink: bool,
    /// An inline `""`, `''` or `()` title, which Comrak's HTML drops (carve#7071).
    empty_title: bool,
    /// The destination and title as GFM reads them where Comrak misread an
    /// escape (carve#7028).
    authored: Option<(String, String)>,
    /// The written form may have an escape, so it is read back (carve#7458).
    probed: bool,
}

struct Definition {
    key: String,
    href: String,
    tooltip: Option<String>,
    /// The definition without its container prefixes, for the unused-note pass.
    source: String,
    /// Carve cannot spell this definition, so references to it are inline.
    inline: bool,
}

impl Evidence {
    /// The sources of the allowed reference definitions, first of each label.
    pub(super) fn definition_sources(&self) -> Vec<String> {
        let policy = crate::options::UrlPolicy::default();
        self.definitions
            .iter()
            .filter(|definition| crate::html::url::allowed(&definition.href, &policy))
            .map(|definition| definition.source.clone())
            .collect()
    }

    /// Applies `back` to every text the scan took from the source.
    pub(super) fn read_back(&mut self, back: impl Fn(&str) -> Option<String>) {
        let apply = |text: &mut String| {
            if let Some(value) = back(text) {
                *text = value;
            }
        };
        for media in &mut self.media {
            apply(&mut media.label);
            if let Some(key) = media.key.as_mut() {
                apply(key);
            }
            if let Some(key) = media.plain_key.as_mut() {
                apply(key);
            }
        }
        for definition in &mut self.definitions {
            apply(&mut definition.key);
            apply(&mut definition.href);
            apply(&mut definition.source);
            if let Some(tooltip) = definition.tooltip.as_mut() {
                apply(tooltip);
            }
        }
        for (key, source) in &mut self.notes {
            apply(key);
            apply(source);
        }
        for (_, _, href) in &mut self.assessed {
            apply(href);
        }
    }

    /// Corrects a decoded destination after the numeric-reference workaround.
    pub(super) fn restore_decoded_hrefs(&mut self, back: impl Fn(&str) -> Option<String>) {
        for media in &mut self.media {
            if let Some(value) = back(&media.href) {
                media.href = value;
            }
            if let Some((href, title)) = media.authored.as_mut() {
                if let Some(value) = back(href) {
                    *href = value;
                }
                if let Some(value) = back(title) {
                    *title = value;
                }
            }
        }
    }
}

/// `gfm` false reads `CommonMark`, which has no notes.
pub(super) fn collect(root: Node<'_>, source: &str, shields: &[usize], gfm: bool) -> Evidence {
    let mut evidence = Evidence::default();
    let mut starts = vec![0];
    for (at, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at + 1);
        }
    }
    let lines: Vec<_> = source.lines().collect();
    let mut code_lines = HashSet::new();
    let mut literal_lines = HashSet::new();
    let mut continued_lines = HashSet::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        if matches!(data.value, NodeValue::Paragraph) {
            continued_lines.extend(data.sourcepos.start.line + 1..=data.sourcepos.end.line);
        }
        if matches!(
            data.value,
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) | NodeValue::Code(_)
        ) {
            code_lines.extend(data.sourcepos.start.line..=data.sourcepos.end.line);
        }
        if let NodeValue::Text(text) = &data.value {
            mark_literal_lines(text, data.sourcepos, &lines, &mut literal_lines);
        }
        if let Some(entry) = media_entry(node, source, &starts, shields) {
            evidence.media.push(entry);
        }
    }
    let text_lines = literal_lines.clone();
    literal_lines.extend(&code_lines);
    if gfm {
        // A line that continues a paragraph opens no note (carve-rs#5319).
        continued_lines.extend(&literal_lines);
        evidence.notes = note_definitions(source, &continued_lines);
    }
    let (definitions, assessed) =
        scan_definitions(&lines, &code_lines, &text_lines, &literal_lines, gfm);
    evidence.definitions = definitions;
    evidence.assessed = assessed;
    resolve_reference_keys(&mut evidence);
    inline_unspellable_definitions(&mut evidence);
    evidence
}

/// The evidence of a link or image node: its authored reference form, autolink
/// spelling and title.
fn media_entry(node: Node<'_>, source: &str, starts: &[usize], shields: &[usize]) -> Option<Media> {
    let data = node.data.borrow();
    let (kind, href) = match &data.value {
        NodeValue::Link(link) => ("link", &link.url),
        NodeValue::Image(link) => ("image", &link.url),
        _ => return None,
    };
    let raw = node_source(source, starts, data.sourcepos)?;
    let label = visible_label(node);
    let autolink = kind == "link" && spelled_as_autolink(raw, &label);
    let (key, form) = if in_cell(node) && cell_pipe_key(raw) {
        (None, None)
    } else {
        reference_form_at(&unquoted(node, raw), data.sourcepos, starts, shields)
    };
    let empty_title = form.is_none()
        && (explicit_empty_title(raw, href)
            || continued_title(source, starts, data.sourcepos, raw, href));
    Some(Media {
        kind,
        href: href.to_owned(),
        label,
        key,
        plain_key: None,
        form,
        autolink,
        empty_title,
        authored: (form.is_none() && raw.starts_with(['[', '!']) && misread_escapes(raw))
            .then(|| escaped_reference_link(raw))
            .flatten(),
        probed: false,
    })
}

/// The source of an inline node without the quote markers of its later lines.
fn unquoted<'r>(node: Node<'_>, raw: &'r str) -> Cow<'r, str> {
    let Some((first, rest)) = raw.split_once('\n') else {
        return Cow::Borrowed(raw);
    };
    let depth = node
        .ancestors()
        .filter(|n| matches!(n.data.borrow().value, NodeValue::BlockQuote))
        .count();
    if depth == 0 {
        return Cow::Borrowed(raw);
    }
    let mut out = String::from(first);
    for line in rest.split('\n') {
        let text = (0..depth).try_fold(line, |line, _| {
            line.trim_start().strip_prefix('>').ok_or(line)
        });
        out.push('\n');
        out.push_str(text.unwrap_or_else(|lazy| lazy));
    }
    Cow::Owned(out)
}

/// GFM resolves labels without case; Carve references use the definition's exact key.
fn resolve_reference_keys(evidence: &mut Evidence) {
    let mut keys = HashMap::new();
    for definition in &evidence.definitions {
        keys.entry(label_key(&unescape(&definition.key)))
            .or_insert(definition);
    }
    for entry in &mut evidence.media {
        if let Some(key) = entry.key.as_mut()
            && let Some(&definition) = keys.get(&label_key(&unescape(key)))
        {
            entry.plain_key = Some(unescape(&definition.key));
            definition.key.clone_into(key);
            if misread_escapes(&definition.source) {
                let title = definition.tooltip.clone().unwrap_or_default();
                entry.authored = Some((definition.href.clone(), title));
            }
        }
    }
}

/// Definitions start only where no paragraph is open.
fn scan_definitions(
    lines: &[&str],
    code_lines: &HashSet<usize>,
    text_lines: &HashSet<usize>,
    literal_lines: &HashSet<usize>,
    gfm: bool,
) -> (Vec<Definition>, Vec<(usize, usize, String)>) {
    let mut definitions = Vec::new();
    let mut assessed = Vec::new();
    let mut seen = HashSet::new();
    let mut open = false;
    let mut at = 0;
    while let Some(&raw) = lines.get(at) {
        let previous = at
            .checked_sub(1)
            .and_then(|above| lines.get(above))
            .copied();
        at += 1;
        let content = source_content(raw);
        if code_lines.contains(&at) || content.is_empty() || closes_block(content) {
            open = false;
            continue;
        }
        open &= !starts_block(raw, previous);
        if open || text_lines.contains(&at) {
            open = true;
            continue;
        }
        let Some(definition) = definition_at(lines, at - 1, literal_lines, gfm) else {
            let body = gfm.then(|| note_body(content)).flatten();
            // An unreferenced note leaves no code node behind, so its fence
            // is skipped here.
            if let Some(fence) = body.and_then(fence_run) {
                at = note_fence_end(lines, at, fence);
            }
            open = body.is_none_or(opens_paragraph);
            continue;
        };
        assessed.push((
            at,
            raw.find('[').map_or(1, |c| c + 1),
            definition.href.clone(),
        ));
        at += definition.source.lines().count().saturating_sub(1);
        if seen.insert(case_fold(&definition.key)) {
            definitions.push(definition);
        }
    }
    (definitions, assessed)
}

/// The body after a GFM `[^x]:` opener, if `content` is one.
fn note_body(content: &str) -> Option<&str> {
    let mut text = content;
    while let Some(after) = list_marker(text) {
        text = after.trim_start();
    }
    let label = note_label(text)?;
    text.get(label.len() + "[^]:".len()..).map(str::trim)
}

/// Whether a block that starts with `text` leaves a paragraph open; a note
/// body that is empty, a heading, a break, a fence or an empty item does not
/// (carve-rs#5318).
fn opens_paragraph(text: &str) -> bool {
    !text.is_empty() && !thematic_break(text) && !interrupts_paragraph(text) && !empty_item(text)
}

/// A list marker with no content: an empty item, no paragraph.
fn empty_item(text: &str) -> bool {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    matches!(text, "-" | "*" | "+")
        || ((1..=9).contains(&digits) && matches!(&text[digits..], "." | ")"))
}

/// Three or more of one of `-`, `*`, `_`, with spaces between; a lone `=` or
/// `--` run opens a paragraph at the start of a block.
fn thematic_break(text: &str) -> bool {
    let marks: Vec<char> = text.chars().filter(|c| !matches!(c, ' ' | '\t')).collect();
    marks.len() >= 3
        && matches!(marks.first(), Some('-' | '*' | '_'))
        && marks.iter().all(|&c| Some(&c) == marks.first())
}

fn in_cell(node: Node<'_>) -> bool {
    node.ancestors()
        .any(|n| matches!(n.data.borrow().value, NodeValue::TableCell))
}

/// A cell reference whose key holds an escaped pipe, which the cell decodes
/// before the reference resolves; it is written inline, as 0.1 wrote it
/// (carve#7422).
fn cell_pipe_key(raw: &str) -> bool {
    authored_reference(raw).is_some_and(|(key, _)| key.contains("\\|"))
}

/// The marker and length of a fence opener.
fn fence_run(text: &str) -> Option<(char, usize)> {
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = text.chars().take_while(|&c| c == mark).count();
    (run >= 3 && (mark == '~' || !text[run..].contains('`'))).then_some((mark, run))
}

/// The line after the fence a note body opens: the note's indented lines up
/// to the closing fence, or the first line the note does not hold.
fn note_fence_end(lines: &[&str], from: usize, (mark, run): (char, usize)) -> usize {
    let mut at = from;
    while let Some(line) = lines.get(at) {
        let mut rest = *line;
        while let Some(after) = rest.trim_start_matches(' ').strip_prefix('>') {
            rest = after.strip_prefix(' ').unwrap_or(after);
        }
        if rest.trim().is_empty() {
            at += 1;
            continue;
        }
        let Some(inner) = rest
            .strip_prefix("    ")
            .or_else(|| rest.strip_prefix('\t'))
        else {
            break;
        };
        at += 1;
        let indent = inner.len() - inner.trim_start_matches(' ').len();
        let inner = inner.trim();
        if indent < 4
            && inner.chars().take_while(|&c| c == mark).count() >= run
            && inner.trim_start_matches(mark).trim().is_empty()
        {
            break;
        }
    }
    at
}

fn quote_depth(line: &str) -> usize {
    line.trim_start()
        .bytes()
        .take_while(|b| matches!(b, b'>' | b' '))
        .filter(|&b| b == b'>')
        .count()
}

/// A line that cannot continue the paragraph above it: a new list item, a deeper
/// quote, an ATX heading or a fence.
fn starts_block(line: &str, previous: Option<&str>) -> bool {
    let content = source_content(line);
    list_marker(content).is_some()
        || interrupts_paragraph(content)
        || previous.is_some_and(|above| quote_depth(line) > quote_depth(above))
}

/// A one-line block after which a definition may start: an ATX heading, a
/// thematic break or a setext underline.
fn closes_block(content: &str) -> bool {
    let marks = content.trim_end_matches(['-', '=', '*', '_', ' ']);
    marks.is_empty() || (interrupts_paragraph(content) && content.starts_with('#'))
}

/// C2-I-078, C2-I-077: a reference label starts with neither `^` nor `@` and holds no line
/// comment, also not in code.
fn spellable_label(key: &str) -> bool {
    !key.starts_with(['^', '@']) && !key.contains(" %%") && !key.contains("\u{a0}%%")
}

/// C2-W-056, C2-B-083: a definition needs a destination without whitespace, a title
/// on one line and a label that a reference can hold.
fn spellable_definition(definition: &Definition) -> bool {
    !definition.href.is_empty()
        && !definition.href.contains([' ', '\t', '\n', '\r'])
        && spellable_label(&definition.key)
        && !definition
            .tooltip
            .as_ref()
            .is_some_and(|tooltip| tooltip.contains(['\n', '\r']))
}

/// References to a definition that Carve cannot spell stay inline links (carve#7445, carve#7479).
fn inline_unspellable_definitions(evidence: &mut Evidence) {
    let mut inline = HashMap::new();
    for definition in &mut evidence.definitions {
        if !spellable_definition(definition) {
            definition.inline = true;
            let empty_title = definition.tooltip.as_deref() == Some("");
            inline.insert(case_fold(&definition.key), empty_title);
        }
    }
    if inline.is_empty() {
        return;
    }
    for entry in &mut evidence.media {
        let found = entry
            .key
            .as_ref()
            .and_then(|key| inline.get(&case_fold(key)));
        if let Some(&empty_title) = found {
            entry.key = None;
            entry.form = None;
            entry.empty_title = empty_title;
        }
    }
}

fn mark_literal_lines(text: &str, pos: Sourcepos, lines: &[&str], marked: &mut HashSet<usize>) {
    for line in pos.start.line..=pos.end.line {
        if lines
            .get(line.saturating_sub(1))
            .is_some_and(|source_line| {
                let content = source_content(source_line);
                !content.is_empty() && text.contains(content)
            })
        {
            marked.insert(line);
        }
    }
}

fn source_content(mut line: &str) -> &str {
    line = line.trim_start();
    while let Some(after) = line.strip_prefix('>') {
        line = after.trim_start();
    }
    line.trim_end()
}

/// The label of a GFM note definition, which holds no whitespace.
pub(super) fn note_label(text: &str) -> Option<&str> {
    let (label, after) = text.strip_prefix("[^")?.split_once(']')?;
    (after.starts_with(':') && !label.is_empty() && !label.contains([' ', '\t'])).then_some(label)
}

fn note_definitions(source: &str, code_lines: &HashSet<usize>) -> Vec<(String, String)> {
    let lines: Vec<_> = source.lines().collect();
    let mut margins = None;
    let mut notes = Vec::new();
    let mut at = 0;
    while let Some(&line) = lines.get(at) {
        at += 1;
        if code_lines.contains(&at) {
            continue;
        }
        let text = without_containers(line);
        let Some(key) = note_label(text) else {
            continue;
        };
        let start = at - 1;
        let mut nested = Vec::new();
        let body = if std::ptr::eq(text.as_ptr(), line.trim_start().as_ptr()) {
            at = top_level_note_end(&lines, at);
            // A definition indented into this note is a note of its own.
            let inner: Vec<&str> = lines
                .get(start + 1..at)
                .unwrap_or(&[])
                .iter()
                .map(|line| {
                    line.strip_prefix("    ")
                        .or_else(|| line.strip_prefix('\t'))
                        .unwrap_or(line)
                })
                .collect();
            // A line indented again is code in the note, not a definition.
            let code: HashSet<usize> = (1..=inner.len())
                .filter(|&n| {
                    inner
                        .get(n - 1)
                        .is_some_and(|line| line.starts_with("    ") || line.starts_with('\t'))
                })
                .collect();
            nested = note_definitions(&inner.join("\n"), &code);
            // The note sits in the list item whose content column its lines
            // share; that indent is no code indent (carve-rs#5342).
            let margin = margins
                .get_or_insert_with(|| list_margins(&lines))
                .get(start)
                .copied()
                .unwrap_or(0);
            // The first line keeps its trailing spaces, a hard break.
            std::iter::once(line.trim_start().to_owned())
                .chain(lines.get(start + 1..at).unwrap_or(&[]).iter().map(|line| {
                    let line = expand_indent(line);
                    let spaces = line.len() - line.trim_start_matches(' ').len();
                    line.get(spaces.min(margin)..).unwrap_or(&line).to_owned()
                }))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            let (body, end) = contained_note(&lines, start, text);
            at = end;
            body
        };
        notes.push((key.to_owned(), body));
        notes.append(&mut nested);
    }
    notes
}

fn without_containers(line: &str) -> &str {
    let mut text = source_content(line);
    while let Some(after) = list_marker(text) {
        text = source_content(after);
    }
    text
}

/// The content column of the list item each line continues, or 0, in one
/// pass over the open items. Tabs count to the next multiple of four.
fn list_margins(lines: &[&str]) -> Vec<usize> {
    let mut open: Vec<usize> = Vec::new();
    let mut margins = Vec::with_capacity(lines.len());
    for line in lines {
        let line = expand_indent(line);
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if line.trim().is_empty() {
            margins.push(open.last().copied().unwrap_or(0));
            continue;
        }
        while open.last().is_some_and(|&column| spaces < column) {
            open.pop();
        }
        margins.push(open.last().copied().unwrap_or(0).min(spaces));
        if list_marker(&line[spaces..]).is_some() {
            open.push(item_content_column(&line, spaces));
        }
    }
    margins
}

/// The leading whitespace of `line` with its tabs expanded to spaces.
fn expand_indent(line: &str) -> std::borrow::Cow<'_, str> {
    let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
    if !line[..lead].contains('\t') {
        return std::borrow::Cow::Borrowed(line);
    }
    let mut out = String::with_capacity(line.len() + 8);
    for ch in line[..lead].chars() {
        let width = if ch == '\t' { 4 - out.len() % 4 } else { 1 };
        out.extend(std::iter::repeat_n(' ', width));
    }
    out.push_str(&line[lead..]);
    std::borrow::Cow::Owned(out)
}

/// The column after a list marker at `spaces` and the whitespace after it;
/// five or more columns of it open code one column past the marker.
fn item_content_column(line: &str, spaces: usize) -> usize {
    let rest = &line[spaces..];
    let marker = rest.find([' ', '\t']).unwrap_or(rest.len());
    let start = spaces + marker;
    let mut column = start;
    for ch in rest[marker..]
        .chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
    {
        column += if ch == '\t' { 4 - column % 4 } else { 1 };
    }
    if column - start > 4 {
        start + 1
    } else {
        column
    }
}

fn top_level_note_end(lines: &[&str], mut at: usize) -> usize {
    while lines.get(at).is_some_and(|line| {
        line.trim().is_empty()
            || line.starts_with("    ")
            || line.starts_with('\t')
            || lazy_line(lines.get(at - 1).copied().unwrap_or(""), line)
    }) {
        at += 1;
    }
    at
}

/// A note inside a quote or list item, without its container prefixes: its
/// paragraph runs over the lines that continue it.
fn contained_note(lines: &[&str], start: usize, first: &str) -> (String, usize) {
    let mut body = first.to_owned();
    let mut previous = first;
    let depth = lines.get(start).map_or(0, |line| {
        let offset = (first.as_ptr() as usize).saturating_sub(line.as_ptr() as usize);
        line.get(..offset)
            .map_or(0, |prefix| prefix.matches('>').count())
    });
    let mut at = start + 1;
    while let Some(&line) = lines.get(at) {
        let content = source_content(line);
        if content.is_empty()
            || quote_depth(line) > depth
            || list_marker(content).is_some()
            || !lazy_line(previous, content)
        {
            break;
        }
        body.push('\n');
        body.push_str(content);
        previous = content;
        at += 1;
    }
    (body, at)
}

/// A paragraph continuation line that no block start interrupts.
fn lazy_line(previous: &str, line: &str) -> bool {
    let text = line.trim_start();
    !previous.trim().is_empty()
        && note_label(text).is_none()
        && !text.starts_with('>')
        && !interrupts_paragraph(text)
        && list_marker(text).is_none()
        && !matches!(text, "-" | "*" | "+")
}

/// An ATX heading or a code fence opener, the block starts that end a paragraph.
fn interrupts_paragraph(text: &str) -> bool {
    let hashes = text.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes)
        && text[hashes..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        return true;
    }
    ['`', '~'].into_iter().any(|fence| {
        let run = text.chars().take_while(|&c| c == fence).count();
        run >= 3 && (fence == '~' || !text[run..].contains('`'))
    })
}

fn node_source<'a>(source: &'a str, starts: &[usize], pos: Sourcepos) -> Option<&'a str> {
    let start = starts
        .get(pos.start.line.checked_sub(1)?)?
        .checked_add(pos.start.column.checked_sub(1)?)?;
    let end = starts
        .get(pos.end.line.checked_sub(1)?)?
        .checked_add(pos.end.column)?;
    source.get(start..end)
}

/// C2-I-124: an angle autolink whose body Carve does not read as one stays a
/// link (carve-js `spelledAsAutolink`).
fn spelled_as_autolink(raw: &str, label: &str) -> bool {
    raw.strip_prefix('<')
        .and_then(|r| r.strip_suffix('>'))
        .is_some_and(|inner| inner == label)
        && !label.contains("](")
        && matches!(crate::inline::angle(raw, 0),
            Some(crate::inline::Angle::Autolink { end, .. }) if end == raw.len())
}

fn visible_label(node: Node<'_>) -> String {
    let mut out = String::new();
    for child in node.descendants().skip(1) {
        match &child.data.borrow().value {
            NodeValue::Text(value) => out.push_str(value),
            NodeValue::Code(value) => out.push_str(&value.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// An inline link or image source ending in an empty title: `""`, `''` or `()`
/// after whitespace, or after a line break and its container prefixes.
fn explicit_empty_title(raw: &str, href: &str) -> bool {
    let Some(inner) = raw.strip_suffix(')') else {
        return false;
    };
    let inner = inner.trim_end_matches([' ', '\t', '\n', '\r']);
    let Some(before) = ["\"\"", "''", "()"]
        .iter()
        .find_map(|pair| inner.strip_suffix(pair))
    else {
        return false;
    };
    if inner.ends_with("()") && href.ends_with("()") {
        return false;
    }
    let line = before.rsplit('\n').next().unwrap_or(before);
    let separated = before.ends_with([' ', '\t', '\n']);
    let prefix_only = before.contains('\n') && line.chars().all(|c| matches!(c, '>' | ' ' | '\t'));
    separated || prefix_only
}

/// Comrak decodes character references before backslash escapes: `\&lt;`
/// becomes `<` and `&#92;&quot;` loses its backslash.
pub(super) fn misread_escapes(text: &str) -> bool {
    text.match_indices('&').any(|(at, _)| {
        let escaped = text[..at].ends_with('\\');
        (escaped || text[at + 1..].starts_with(['#', 'b']))
            && super::hub::character_reference(text, at)
                .is_some_and(|(value, _)| escaped || value == "\\")
    })
}

/// A destination and title that comrak misreads, read again with an escaped
/// `&` as `&amp;` and a referenced backslash twice.
fn escaped_reference_link(raw: &str) -> Option<(String, String)> {
    let arena = comrak::Arena::new();
    let options = super::hub::markdown_options("", true);
    let mut spelled = String::with_capacity(raw.len() + 8);
    let mut at = 0;
    while let Some(c) = raw.get(at..).and_then(|rest| rest.chars().next()) {
        let end = at + c.len_utf8();
        let next = raw.get(end..).and_then(|rest| rest.chars().next());
        at = match (c, next) {
            ('\\', Some('&')) => {
                spelled.push_str("&amp;");
                end + 1
            }
            ('\\', Some(next)) => {
                spelled.extend([c, next]);
                end + next.len_utf8()
            }
            ('&', _) => match super::hub::character_reference(raw, at) {
                Some((value, end)) if value == "\\" => {
                    spelled.push_str("&#92;&#92;");
                    end
                }
                _ => {
                    spelled.push(c);
                    end
                }
            },
            _ => {
                spelled.push(c);
                end
            }
        };
    }
    let root = comrak::parse_document(&arena, &spelled, &options);
    root.descendants()
        .find_map(|node| match &node.data.borrow().value {
            NodeValue::Link(link) | NodeValue::Image(link) => {
                let url = super::hub::authored_destination(&link.url, false);
                Some((url, link.title.clone()))
            }
            _ => None,
        })
}

/// Comrak ends a link whose title is on the next line at its first line; the
/// source then runs to a `)` of that next line.
fn continued_title(source: &str, starts: &[usize], pos: Sourcepos, raw: &str, href: &str) -> bool {
    if raw.ends_with(')') {
        return false;
    }
    let start = starts
        .get(pos.start.line.wrapping_sub(1))
        .map(|line| line + pos.start.column.saturating_sub(1));
    let (Some(start), Some(&next)) = (start, starts.get(pos.end.line)) else {
        return false;
    };
    let line = source.get(next..).and_then(|rest| rest.split('\n').next());
    line.into_iter()
        .flat_map(|line| line.match_indices(')'))
        .filter_map(|(close, _)| source.get(start..=next + close))
        .any(|whole| explicit_empty_title(whole, href))
}

/// The authored key of a reference and its form.
fn authored_reference(raw: &str) -> Option<(&str, &'static str)> {
    let text = raw.strip_prefix('!').unwrap_or(raw);
    if !text.starts_with('[') || !text.ends_with(']') {
        return None;
    }
    let label_end = closing_bracket(text)?;
    let label = text.get(1..label_end).unwrap_or("");
    let suffix = text.get(label_end + 1..).unwrap_or("");
    if suffix == "[]" {
        Some((label, "collapsed"))
    } else if let Some(key) = suffix.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some((key, "full"))
    } else if suffix.is_empty() {
        let form = if is_alert_label(label) {
            "collapsed"
        } else {
            "shortcut"
        };
        Some((label, form))
    } else {
        None
    }
}

fn reference_form(raw: &str) -> (Option<String>, Option<&'static str>) {
    let Some((key, form)) = authored_reference(raw) else {
        return (None, None);
    };
    let key = spellable_key(&crate::chars::fold_label(&decoded(key)));
    if key.is_empty() {
        (None, None)
    } else {
        (Some(key), Some(form))
    }
}

pub(super) fn reference_form_at(
    raw: &str,
    pos: Sourcepos,
    starts: &[usize],
    shields: &[usize],
) -> (Option<String>, Option<&'static str>) {
    let (key, form) = reference_form(raw);
    let end = starts
        .get(pos.end.line.saturating_sub(1))
        .map(|start| start + pos.end.column);
    if form == Some("shortcut") && end.is_some_and(|at| shields.binary_search(&at).is_ok()) {
        (key, Some("collapsed"))
    } else {
        (key, form)
    }
}

fn closing_bracket(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '[' {
            depth += 1;
        }
        if c == ']' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

fn is_alert_label(label: &str) -> bool {
    matches!(
        label,
        "!NOTE" | "!TIP" | "!IMPORTANT" | "!WARNING" | "!CAUTION"
    )
}

/// Backslash escapes and character references in one pass, as `CommonMark`
/// reads them: an escaped `&` stays literal (carve#7028).
fn decoded(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut at = 0;
    while let Some(c) = value.get(at..).and_then(|rest| rest.chars().next()) {
        let next = value.as_bytes().get(at + 1);
        if c == '\\'
            && let Some(escaped) = next.filter(|next| next.is_ascii_punctuation())
        {
            out.push(char::from(*escaped));
            at += 2;
        } else if c == '&'
            && let Some((text, end)) = super::hub::character_reference(value, at)
        {
            out.push_str(&text);
            at = end;
        } else {
            out.push(c);
            at += c.len_utf8();
        }
    }
    out
}

/// A Carve key is raw label text: the brackets and backslashes the unescaped label holds are escaped again.
fn spellable_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        if matches!(c, '\\' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                if next.is_ascii_punctuation() {
                    out.push(next);
                } else {
                    out.push('\\');
                    out.push(next);
                }
            } else {
                out.push('\\');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn definition_at(
    lines: &[&str],
    at: usize,
    literal_lines: &HashSet<usize>,
    gfm: bool,
) -> Option<Definition> {
    let mut text = source_content(lines.get(at)?);
    while let Some(after) = list_marker(text) {
        text = after.trim_start();
    }
    // A GFM `[^x]:` line is a note; in `CommonMark` it is a definition.
    if !text.starts_with('[') || (gfm && note_label(text).is_some()) {
        return None;
    }
    let (candidate, end) = definition_label(lines, at, text, literal_lines)?;
    let close = closing_bracket(&candidate)?;
    let key = candidate.get(1..close)?;
    let rest = candidate.get(close + 1..)?.strip_prefix(':')?.trim_start();
    if !link_label(key) {
        return None;
    }
    let key = spellable_key(&crate::chars::fold_label(&decoded(key)));
    let (rest, value_at) = if rest.is_empty() {
        let next = definition_source_line(lines, end + 1, literal_lines).unwrap_or("");
        if next.is_empty() {
            (rest, end)
        } else {
            (next.trim_start(), end + 1)
        }
    } else {
        (rest, end)
    };
    let following = title_lines(lines, value_at + 1, literal_lines);
    let (mut definition, title_lines) = definition_value(key, rest, &following)?;
    let last = value_at + title_lines;
    definition.source = std::iter::once(text)
        .chain(
            (at + 1..=last).filter_map(|line| definition_source_line(lines, line, literal_lines)),
        )
        .collect::<Vec<_>>()
        .join("\n");
    Some(definition)
}

/// The lines a title may continue over: up to a blank line or a block start.
fn title_lines<'a>(lines: &[&'a str], from: usize, literal_lines: &HashSet<usize>) -> Vec<&'a str> {
    (from..)
        .map_while(|line| definition_source_line(lines, line, literal_lines))
        .take_while(|line| {
            !line.is_empty() && list_marker(line).is_none() && !interrupts_paragraph(line)
        })
        .collect()
}

/// A link label holds text and no unescaped bracket.
fn link_label(label: &str) -> bool {
    let mut escaped = false;
    !label.is_empty()
        && label.bytes().all(|b| {
            let literal = b != b'[' || escaped;
            escaped = b == b'\\' && !escaped;
            literal
        })
}

fn definition_label(
    lines: &[&str],
    at: usize,
    first: &str,
    literal_lines: &HashSet<usize>,
) -> Option<(String, usize)> {
    let mut candidate = first.to_owned();
    let mut end = at;
    while closing_bracket(&candidate).is_none() {
        if candidate.len() >= 1000 {
            return None;
        }
        end += 1;
        let next = definition_source_line(lines, end, literal_lines)?;
        if next.is_empty() {
            return None;
        }
        candidate.push(' ');
        candidate.push_str(next);
    }
    Some((candidate, end))
}

fn definition_source_line<'a>(
    lines: &[&'a str],
    at: usize,
    literal_lines: &HashSet<usize>,
) -> Option<&'a str> {
    if literal_lines.contains(&(at + 1)) {
        return None;
    }
    lines.get(at).map(|line| source_content(line))
}

/// The definition and how many lines below the destination line its title takes.
fn definition_value(key: String, rest: &str, following: &[&str]) -> Option<(Definition, usize)> {
    let (href, tail) = if let Some(after) = rest.strip_prefix('<') {
        after.split_once('>')?
    } else {
        let end = rest
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        rest.split_at(end)
    };
    let (tooltip, title_lines) = if tail.trim().is_empty() {
        // A title below that does not parse leaves the definition without one.
        match following.split_first() {
            Some((first, more)) => title(first, more).map_or((None, 0), |(t, n)| (Some(t), n + 1)),
            None => (None, 0),
        }
    } else if tail.starts_with(char::is_whitespace) {
        let (t, n) = title(tail.trim_start(), following)?;
        (Some(t), n)
    } else {
        return None;
    };
    Some((
        Definition {
            key,
            href: super::hub::authored_destination(&decoded(href), false),
            tooltip,
            source: String::new(),
            inline: false,
        },
        title_lines,
    ))
}

pub(super) fn list_marker(text: &str) -> Option<&str> {
    let rest = if let Some(rest) = text
        .strip_prefix(['-', '+', '*'])
        .filter(|rest| rest.starts_with([' ', '\t']))
    {
        rest
    } else {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        text.get(digits..)?.strip_prefix(['.', ')'])?
    };
    rest.strip_prefix([' ', '\t'])
}

/// A link title that opens `first` and may continue over `more`, with only
/// whitespace after its closer; also the number of `more` lines it takes.
fn title(first: &str, more: &[&str]) -> Option<(String, usize)> {
    let (open, close) = match first.chars().next()? {
        '"' => ('"', '"'),
        '\'' => ('\'', '\''),
        '(' => ('(', ')'),
        _ => return None,
    };
    let mut value = String::new();
    let mut escaped = false;
    for (index, line) in std::iter::once(&first[1..])
        .chain(more.iter().copied())
        .enumerate()
    {
        if index > 0 {
            value.push('\n');
        }
        for (at, c) in line.char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == close {
                return line[at + 1..]
                    .trim()
                    .is_empty()
                    .then(|| (decoded(&value), index));
            } else if open == '(' && c == '(' {
                return None;
            }
            value.push(c);
        }
        escaped = false;
    }
    None
}

pub(super) fn restore(children: &mut Vec<Value>, evidence: &Evidence, math: bool) {
    if evidence.media.is_empty() && evidence.definitions.is_empty() && evidence.notes.is_empty() {
        return;
    }
    let mut media = evidence.media.clone();
    let mut queues = MediaQueues::new();
    for (index, entry) in media.iter().enumerate() {
        queues
            .entry((
                entry.kind.to_owned(),
                percent_decode(&entry.href),
                entry.label.clone(),
            ))
            .or_default()
            .push_back(index);
    }
    for child in children.iter_mut() {
        restore_node(child, &mut media, &mut queues);
    }
    spell_references(children, &media);
    restore_unused_notes(children, evidence, math);
    order_notes_by_source(children, evidence);
    let policy = crate::options::UrlPolicy::default();
    for definition in &evidence.definitions {
        if definition.inline || !crate::html::url::allowed(&definition.href, &policy) {
            continue;
        }
        let mut value = obj! {"type" => "link_reference_definition", "namespace" => "link",
        "key" => &definition.key, "href" => &definition.href};
        if let Some(tooltip) = &definition.tooltip
            && let Some(map) = value.as_object_mut()
        {
            map.insert("tooltip".into(), tooltip.clone().into());
        }
        children.push(value);
    }
    restore_note_labels(children, evidence);
}

/// A label as GFM matches it: whitespace folded, case folded.
pub(super) fn label_key(label: &str) -> String {
    let label = label
        .split([' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    case_fold(&label)
}

/// The full Unicode case fold `CommonMark` matches labels with; `ẞ` folds to `ss`.
pub(super) fn case_fold(label: &str) -> String {
    if label.is_ascii() {
        label.to_ascii_lowercase()
    } else {
        caseless::default_case_fold_str(label)
    }
}

/// The HTML note section lists notes by first reference; the top-level
/// definitions go back into the source order of their first definition (carve#7142).
fn order_notes_by_source(children: &mut [Value], evidence: &Evidence) {
    let slots: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| child["type"] == "footnote")
        .map(|(at, _)| at)
        .collect();
    if slots.len() < 2 {
        return;
    }
    let mut ranks: HashMap<String, usize> = HashMap::new();
    for (index, (key, _)) in evidence.notes.iter().enumerate() {
        ranks.entry(label_key(key)).or_insert(index);
    }
    let rank = |node: &Value| {
        let key = percent_decode(node["key"].as_str().unwrap_or(""));
        ranks
            .get(&label_key(&key))
            .copied()
            .unwrap_or(evidence.notes.len())
    };
    let mut notes: Vec<Value> = slots
        .iter()
        .map(|&at| children.get_mut(at).map(Value::take).unwrap_or_default())
        .collect();
    notes.sort_by_key(rank);
    for (at, note) in slots.into_iter().zip(notes) {
        if let Some(slot) = children.get_mut(at) {
            *slot = note;
        }
    }
}

/// Each note and reference takes its first definition's label as written,
/// whitespace folded (carve#7172, C2-I-079); the HTML id percent-encodes it.
fn restore_note_labels(children: &mut [Value], evidence: &Evidence) {
    if evidence.notes.is_empty() {
        return;
    }
    let mut labels: HashMap<String, String> = HashMap::new();
    for (key, _) in &evidence.notes {
        let folded = key
            .split([' ', '\t', '\n', '\r'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        labels.entry(label_key(key)).or_insert(folded);
    }
    // A table cell keeps an encoded bare `|`, which would split the cell; a
    // label that escapes it stays as written (carve#7255).
    labels.retain(|_, label| {
        !label.contains('|') || label.contains("\\|") || !in_table_cell(children, label)
    });
    if labels.is_empty() {
        return;
    }
    let mut pending: Vec<&mut Value> = children.iter_mut().collect();
    while let Some(node) = pending.pop() {
        if node.is_object()
            && matches!(node["type"].as_str(), Some("footnote" | "footnote_ref"))
            && let Some(key) = node["key"].as_str()
            && let Some(label) = labels.get(&label_key(&percent_decode(key)))
        {
            node.set("key", label.clone());
        }
        match node {
            Value::Array(items) => pending.extend(items.iter_mut()),
            Value::Object(map) => pending.extend(
                map.values_mut()
                    .filter(|value| value.is_array() || value.is_object()),
            ),
            _ => {}
        }
    }
}

fn in_table_cell(children: &[Value], label: &str) -> bool {
    let folded = label_key(label);
    let mut pending: Vec<(&Value, bool)> = children.iter().map(|child| (child, false)).collect();
    while let Some((node, in_table)) = pending.pop() {
        let in_table = in_table || node["type"] == "table";
        if in_table
            && node["type"] == "footnote_ref"
            && node["key"]
                .as_str()
                .is_some_and(|key| label_key(&percent_decode(key)) == folded)
        {
            return true;
        }
        match node {
            Value::Array(items) => pending.extend(items.iter().map(|item| (item, in_table))),
            Value::Object(map) => pending.extend(map.values().map(|value| (value, in_table))),
            _ => {}
        }
    }
    false
}

/// Comrak renders a footnote only after a call; an unused note is imported from a
/// synthetic document that calls it, with every note and allowed definition.
fn restore_unused_notes(children: &mut Vec<Value>, evidence: &Evidence, math: bool) {
    let mut present: HashSet<String> = children
        .iter()
        .filter(|child| child.get("type").and_then(Value::as_str) == Some("footnote"))
        .filter_map(|child| child.get("key").and_then(Value::as_str))
        .map(case_fold)
        .collect();
    let missing: Vec<&str> = evidence
        .notes
        .iter()
        .map(|(key, _)| key.as_str())
        .filter(|key| !present.contains(&case_fold(key)))
        .collect();
    if missing.is_empty() {
        return;
    }
    let calls: Vec<String> = missing.iter().map(|key| format!("[^{key}]")).collect();
    let policy = crate::options::UrlPolicy::default();
    let sources: Vec<&str> = evidence
        .notes
        .iter()
        .map(|(_, source)| source.as_str())
        .chain(
            evidence
                .definitions
                .iter()
                .filter(|definition| crate::html::url::allowed(&definition.href, &policy))
                .map(|definition| definition.source.as_str()),
        )
        .collect();
    let synthetic = format!("{}\n\n{}\n", calls.join(" "), sources.join("\n\n"));
    let Some(tree) = super::hub::import_notes(&synthetic, math) else {
        return;
    };
    for node in tree
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let fresh = node["type"] == "footnote"
            && node["key"]
                .as_str()
                .is_some_and(|key| present.insert(case_fold(key)));
        if fresh {
            children.push(node.clone());
        }
    }
}

/// The reference forms of an abbreviation expansion re-read with the document's
/// definitions (carve#7138). Strike markers change link text, so links match in
/// order; 0.1 wrote image references and full links in full, other links collapsed.
pub(super) fn restore_expansion_references(children: &mut [Value], source: &str) {
    let arena = comrak::Arena::new();
    let options = super::hub::markdown_options(source, true);
    let root = comrak::parse_document(&arena, source, &options);
    let evidence = collect(root, source, &[], true);
    let keys: HashMap<String, &str> = evidence
        .definitions
        .iter()
        .map(|definition| (case_fold(&definition.key), definition.key.as_str()))
        .collect();
    let mut media = evidence.media.clone();
    // The key is spelled as its definition writes it; a collapsed reference
    // then spelled otherwise than its label needs the full form.
    for entry in &mut media {
        if let Some(key) = entry.key.as_mut()
            && let Some(written) = keys.get(&case_fold(key))
            && key != written
        {
            (*written).clone_into(key);
            if entry.form == Some("collapsed") || entry.form == Some("shortcut") {
                entry.form = Some("full");
            }
        }
    }
    let mut queues = MediaQueues::new();
    for (index, entry) in media.iter_mut().enumerate() {
        entry.form = entry.form.map(|form| {
            if entry.kind == "image" || form == "full" {
                "full"
            } else {
                "collapsed"
            }
        });
        // An autolink keeps matching by its text.
        let label = if entry.autolink {
            entry.label.clone()
        } else {
            String::new()
        };
        queues
            .entry((entry.kind.to_owned(), percent_decode(&entry.href), label))
            .or_default()
            .push_back(index);
    }
    for child in children.iter_mut() {
        restore_ordered(child, &media, &mut queues);
    }
}

fn restore_ordered(node: &mut Value, media: &[Media], queues: &mut MediaQueues) {
    let kind = match node["type"].as_str() {
        Some("link") => "link",
        Some("image") => "image",
        _ => "",
    };
    if !kind.is_empty() {
        let href = percent_decode(
            node[if kind == "link" { "href" } else { "src" }]
                .as_str()
                .unwrap_or(""),
        );
        let label = if kind == "link" {
            text_of(&node["children"])
        } else {
            String::new()
        };
        let index = queues
            .get_mut(&(kind.to_owned(), href.clone(), label.clone()))
            .and_then(VecDeque::pop_front)
            .or_else(|| {
                queues
                    .get_mut(&(kind.to_owned(), href, String::new()))
                    .and_then(VecDeque::pop_front)
            });
        let entry = index.and_then(|index| media.get(index));
        if let Some(entry) = entry.filter(|entry| entry.autolink) {
            let authored = entry.href.clone();
            *node = obj! {"type" => "autolink", "href" => &authored};
            if label != authored {
                node.set("text", label);
            }
            return;
        }
        if let Some(entry) = entry
            && let (Some(key), Some(form)) = (&entry.key, entry.form)
            && let Some(map) = node.as_object_mut()
        {
            map.insert("key".into(), key.clone().into());
            map.insert("namespace".into(), "link".into());
            map.insert("refForm".into(), form.into());
            map.remove("tooltip");
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            restore_ordered(child, media, queues);
        }
    }
}

fn restore_node(node: &mut Value, media: &mut [Media], queues: &mut MediaQueues) {
    let kind = match node["type"].as_str() {
        Some("link") => "link",
        Some("image") => "image",
        _ => "",
    };
    if !kind.is_empty() {
        let href = node[if kind == "link" { "href" } else { "src" }]
            .as_str()
            .unwrap_or("");
        let label = if kind == "link" {
            text_of(&node["children"])
        } else {
            node["alt"].as_str().unwrap_or("").to_owned()
        };
        let key = (kind.to_owned(), percent_decode(href), label.clone());
        if let Some(entry) = queues
            .get_mut(&key)
            .and_then(VecDeque::pop_front)
            .and_then(|index| media.get_mut(index))
        {
            if entry.autolink {
                let authored = entry.href.clone();
                *node = obj! {"type" => "autolink", "href" => &authored};
                if label != authored {
                    node.set("text", label);
                }
                return;
            }
            restore_authored(node, entry, kind);
            if let (Some(key), Some(form)) = (&entry.key, entry.form) {
                let form = spelled_form(node, entry, kind, form);
                entry.probed = form != "full" && !bare_reference(node, kind, key);
                if let Some(map) = node.as_object_mut() {
                    map.insert("key".into(), key.clone().into());
                    map.insert("namespace".into(), "link".into());
                    map.insert("refForm".into(), form.into());
                    map.remove("tooltip");
                }
                if entry.probed {
                    crate::import::probe_reference(node);
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            restore_node(child, media, queues);
        }
    }
    unset_shortcut_role(node);
}

/// C2-B-197: a shortcut alone in a paragraph is no block image.
fn unset_shortcut_role(node: &mut Value) {
    let shortcut = node["type"] == "paragraph"
        && node["role"] == "image"
        && node["children"]
            .as_array()
            .and_then(|children| children.first())
            .is_some_and(|child| child["type"] == "image" && child["refForm"] == "shortcut");
    if shortcut && let Some(map) = node.as_object_mut() {
        map.remove("role");
    }
}

/// C2-I-079: an escape in the written text, as in `What\'s new`, changes the key, so that
/// reference is written in full (carve#7458).
fn spell_references(children: &mut [Value], media: &[Media]) {
    if media.iter().any(|entry| entry.probed) {
        let keys = media.iter().filter_map(|entry| entry.key.clone()).collect();
        crate::import::spell_references(children, &keys);
    }
}

/// Text of these characters is written without an escape, as `PR #12` and `v1.0.0`.
fn bare_text(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let bare = match c {
            ' ' | '.' | '-' => !matches!(chars.peek(), Some(' ' | '.' | '-')),
            '#' => {
                let mut digits = false;
                while chars.next_if(char::is_ascii_digit).is_some() {
                    digits = true;
                }
                digits
                    && !chars
                        .peek()
                        .is_some_and(|&c| matches!(c, '_' | '.' | '-') || crate::chars::is_word(c))
            }
            _ => c == '_' || crate::chars::is_word(c),
        };
        if !bare {
            return false;
        }
    }
    !text.is_empty()
}

fn bare_reference(node: &Value, kind: &str, key: &str) -> bool {
    let text = if kind == "image" {
        node["alt"].as_str()
    } else {
        match node["children"].as_array().map(Vec::as_slice) {
            Some([child]) if child["type"] == "text" => child["value"].as_str(),
            _ => None,
        }
    };
    text.is_some_and(|text| bare_text(text) && crate::chars::fold_label(text) == key)
}

/// A shortcut or collapsed reference needs the full form when its visible text
/// no longer names the definition key (C2-I-079, carve#7150).
fn spelled_form(node: &Value, entry: &Media, kind: &str, form: &'static str) -> &'static str {
    if form == "full" {
        return form;
    }
    let Some(key) = &entry.plain_key else {
        return form;
    };
    let text = if kind == "image" {
        node["alt"].as_str()
    } else {
        match node["children"].as_array().map(Vec::as_slice) {
            Some([]) => return form,
            Some([child]) if child["type"] == "text" => child["value"].as_str(),
            _ => None,
        }
    };
    if text.is_some_and(|text| crate::chars::fold_label(text) == *key) {
        form
    } else {
        "full"
    }
}

/// The destination, title or empty title the GFM source holds and Comrak lost.
fn restore_authored(node: &mut Value, entry: &Media, kind: &str) {
    if let Some((href, title)) = &entry.authored {
        let field = if kind == "link" { "href" } else { "src" };
        node.set(field, href.clone());
        if !title.is_empty() {
            node.set("tooltip", title.clone());
        }
    }
    if entry.empty_title && node.get("tooltip").is_none() {
        node.set("tooltip", "");
    }
}

fn text_of(nodes: &Value) -> String {
    let mut out = String::new();
    if let Some(nodes) = nodes.as_array() {
        for node in nodes {
            if let Some(text) = node["value"].as_str() {
                out.push_str(text);
            } else if node["type"] == "soft_break" || node["type"] == "hard_break" {
                out.push('\n');
            } else if node["type"] == "image" {
                out.push_str(node["alt"].as_str().unwrap_or(""));
            } else if let Some(children) = node.get("children") {
                out.push_str(&text_of(children));
            }
        }
    }
    out
}

pub(super) fn percent_decode(value: &str) -> String {
    let mut out = Vec::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%'
            && let (Some(a), Some(b)) = (
                bytes.get(at + 1).and_then(|b| (*b as char).to_digit(16)),
                bytes.get(at + 2).and_then(|b| (*b as char).to_digit(16)),
            )
            && let Ok(decoded) = u8::try_from(a * 16 + b)
        {
            out.push(decoded);
            at += 3;
            continue;
        }
        out.push(byte);
        at += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| value.to_owned())
}
