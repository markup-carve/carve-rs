//! Private Markdown export blocks more stage.

use super::*;

pub(super) fn code_block(m: &mut State<'_, '_>, node: &Value) -> String {
    let content = clean(sv(node, "value").unwrap_or(""));
    let info = fence_info(m, node);
    let delimiter = fence(&content, if info.contains('`') { '~' } else { '`' });
    let body = if content.is_empty() || content.ends_with('\n') {
        content
    } else {
        format!("{content}\n")
    };
    let separator = if info.starts_with(delimiter.chars().next().unwrap_or('`')) {
        " "
    } else {
        ""
    };
    format!("{delimiter}{separator}{info}\n{body}{delimiter}\n\n")
}

pub(super) fn quote(inner: &str) -> String {
    let lines: Vec<String> = inner
        .trim_end_matches('\n')
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                ">".into()
            } else {
                format!("> {line}")
            }
        })
        .collect();
    format!("{}\n\n", lines.join("\n"))
}

/// Puts `marker` before the first line and indents the others by `pad`; an
/// empty line takes no indentation.
pub(super) fn with_marker(marker: &str, content: &str, pad: usize) -> String {
    let indent = " ".repeat(pad);
    let lines: Vec<String> = content
        .trim_end_matches('\n')
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            if at == 0 {
                trim_end_line(&format!("{marker}{line}")).to_string()
            } else if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect();
    format!("{}\n", lines.join("\n"))
}

pub(super) fn list_block(m: &mut State<'_, '_>, node: &Value, mark: &str) -> R {
    let marker = node.get("marker").unwrap_or(&Value::Null);
    let ordered = sv(marker, "kind") == Some("ordered");
    if ordered && let Some(style) = sv(marker, "style").filter(|st| *st != "1") {
        let message = format!("Dropped the ordered list style \"{style}\" in Markdown");
        m.x.loss(node, "list-style-dropped", message);
    }
    let tight = sv(node, "spacing") == Some("tight") && !paragraphs_all_wrapped(node);
    let mut counter = int(marker, "start").unwrap_or(1);
    let mut out = String::new();
    for (at, item) in children(node).iter().enumerate() {
        if !tight && at > 0 {
            out.push('\n');
        }
        let mut prefix = if ordered {
            let p = format!("{counter}{mark} ");
            counter += 1;
            p
        } else {
            format!("{mark} ")
        };
        let pad = prefix.chars().count();
        if let Some(task) = item.get("task") {
            prefix.push_str(if matches!(sv(task, "mark"), Some("x" | "X")) {
                "[x] "
            } else {
                "[ ] "
            });
        }
        let content = item_content(m, children(item), tight, mark)?;
        out.push_str(&with_marker(&prefix, &content, pad));
    }
    out.push('\n');
    Ok(out)
}

/// A tight list writes a paragraph bare only as the first block of its item
/// (C2-H-034). Where no item starts with one, every paragraph has `<p>`,
/// which Markdown gives only a loose list. An unresolved include renders
/// bare like a tight paragraph.
fn paragraphs_all_wrapped(node: &Value) -> bool {
    let items = children(node);
    items.iter().all(|item| {
        children(item)
            .iter()
            .map(ty)
            .find(|kind| *kind != "comment")
            .is_none_or(|kind| kind != "paragraph" && kind != "include")
    }) && items
        .iter()
        .any(|item| children(item).iter().any(visible_paragraph))
}

/// A paragraph of comments alone writes nothing.
fn visible_paragraph(block: &Value) -> bool {
    ty(block) == "paragraph" && children(block).iter().any(|inline| ty(inline) != "comment")
}

static INTERRUPTERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^>",
        r"^#{1,6}(?:[ \t]|$)",
        r"^(?:`{3,}|~{3,})",
        r"^[-*+][ \t]+\S",
        r"^1[.)][ \t]+\S",
        r"^(?:\*[ \t]*){3,}$",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static DELIMITER_ROW: Re = LazyLock::new(|| Regex::new(r"^\|(?:[ \t]*:?-+:?[ \t]*\|)+$").ok());

pub(super) fn last_line(text: &str) -> &str {
    text.split('\n')
        .rfind(|l| !trim_line(l).is_empty())
        .unwrap_or("")
}

/// Whether a tight item may write `written` right under the block above,
/// with no blank line that makes it loose.
pub(super) fn separator_can_go(written: &str, above: Option<&str>, above_written: &str) -> bool {
    let mut lines = written.split('\n');
    let first = lines.next().unwrap_or("");
    let second = lines.next().unwrap_or("");
    if first.starts_with('|') {
        return hit(&DELIMITER_ROW, second)
            && above.is_some_and(|a| {
                matches!(a, "paragraph" | "heading" | "code_block" | "thematic_break")
            });
    }
    if matches!(above, Some("code_block" | "thematic_break" | "heading")) {
        return true;
    }
    if first.starts_with('>') && last_line(above_written).starts_with('>') {
        return false;
    }
    INTERRUPTERS.iter().any(|opener| opener.is_match(first))
}

/// The blocks of an item; a tight item drops the blank line between two
/// blocks wherever the second interrupts.
pub(super) fn item_content(m: &mut State<'_, '_>, nodes: &[Value], tight: bool, mark: &str) -> R {
    let mut out = String::new();
    let mut above: Option<&str> = None;
    let mut above_written = String::new();
    let mut run = BlockRun::default();
    for child in nodes {
        run.out.clear();
        write_block(m, &mut run, child)?;
        let mut written = std::mem::take(&mut run.out);
        if written.is_empty() {
            continue;
        }
        if tight
            && ty(child) == "thematic_break"
            && matches!(above, Some("paragraph" | "block_quote"))
        {
            written = "***\n\n".into();
        }
        // `- ---` is a thematic break on its own, which would end the list.
        if above.is_none() && mark == "-" && ty(child) == "thematic_break" {
            written = "***\n\n".into();
        }
        if (tight || above == Some("list"))
            && out.ends_with("\n\n")
            && separator_can_go(&written, above, &above_written)
        {
            out.pop();
        }
        out.push_str(&written);
        above = Some(ty(child));
        above_written = written;
    }
    Ok(out)
}

pub(super) fn cell_text(m: &mut State<'_, '_>, cell: &Value) -> R {
    let text = single_line(m, |m| {
        let mut parts = Vec::new();
        for child in children(cell) {
            if ty(child) == "cell_paragraph" {
                parts.push(inlines(m, children(child))?);
            } else if ty(child) == "code_block" {
                parts.push(cell_code_text(child));
            } else {
                let written = blocks(m, std::slice::from_ref(child))?;
                let mut folded = String::new();
                let mut breaks = false;
                for c in trim_line(&written).chars() {
                    if c == '\n' {
                        breaks = true;
                        continue;
                    }
                    if breaks {
                        folded.push(' ');
                        breaks = false;
                    }
                    folded.push(c);
                }
                parts.push(folded);
            }
        }
        Ok(parts.join(" "))
    })?;
    Ok(escape_pipes(trim_line(&text.replace(['\r', '\n'], " "))))
}

/// A cell holds one line of inline content, so a code block gives its text without the fence (carve-js#5814).
pub(super) fn cell_code_text(node: &Value) -> String {
    let value = sv(node, "value").unwrap_or("");
    let mut content = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                content.push(' ');
            }
            '\n' => content.push(' '),
            _ => content.push(c),
        }
    }
    let written = if content.contains(['\\', '`', '*', '~', '[', ']', '_', '<', '&']) {
        escape_text(&content, false)
    } else {
        clean(&content)
    };
    trim_line(&written).to_owned()
}

/// GFM splits a row on every `|` that no backslash escapes, code spans included.
pub(super) fn escape_pipes(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    for ch in cell.chars() {
        if ch == '|' {
            out.push_str("\\|");
        } else {
            out.push(ch);
        }
    }
    out
}

pub(super) fn table_cells(
    m: &mut State<'_, '_>,
    row: &Value,
    is_header: bool,
    span_sources: &[Option<&Value>],
) -> Result<Vec<String>, Error> {
    let mut cells = Vec::new();
    for (column, cell) in children(row).iter().enumerate() {
        let source = cell
            .get("span")
            .and_then(|_| span_sources.get(column).copied().flatten());
        if source.is_some()
            || int(cell, "colspan").unwrap_or(1) > 1
            || int(cell, "rowspan").unwrap_or(1) > 1
        {
            m.x.loss(
                source.unwrap_or(cell),
                "table-span-flattened",
                "Flattened a spanned table cell while rendering markdown",
            );
        }
        if !is_header && flag(cell, "header") {
            m.x.loss(
                cell,
                "table-header-cell-demoted",
                "Wrote a header cell as an ordinary cell in Markdown",
            );
        }
        cells.push(if cell.get("span").is_none() {
            cell_text(m, cell)?
        } else {
            String::new()
        });
    }
    Ok(cells)
}

/// The rows of a table in order, comments left out.
pub(super) fn rows_of(node: &Value) -> impl Iterator<Item = &Value> {
    children(node)
        .iter()
        .filter(|section| ty(section) != "comment")
        .flat_map(children)
        .filter(|row| ty(row) != "comment")
}

/// A table without a header row: each column takes the alignment of its
/// first cell that has one, as 0.1 wrote it (carve#7146).
pub(super) fn body_aligns(node: &Value) -> Vec<Option<&str>> {
    let mut aligns: Vec<Option<&str>> = Vec::new();
    for row in rows_of(node) {
        for (at, cell) in children(row).iter().enumerate() {
            if aligns.len() <= at {
                aligns.resize(at + 1, None);
            }
            if let Some(slot @ None) = aligns.get_mut(at) {
                *slot = sv(cell, "align");
            }
        }
    }
    aligns
}

/// The alignment row cell of a column.
pub(super) fn align_cell(column: Option<&Value>, fallback: Option<&str>) -> &'static str {
    let value = column
        .and_then(|c| sv(c, "resolvedAlign").or_else(|| sv(c, "align")))
        .or(fallback);
    match value {
        Some("left") => ":---",
        Some("center") => ":---:",
        Some("right") => "---:",
        _ => "---",
    }
}

pub(super) fn table(m: &mut State<'_, '_>, node: &Value) -> R {
    table_with_sources(m, node, &[])
}

pub(super) fn table_with_sources(
    m: &mut State<'_, '_>,
    node: &Value,
    span_sources: &[Vec<Option<&Value>>],
) -> R {
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    {
        for (index, row) in rows_of(node).enumerate() {
            let cells_of = children(row);
            let is_header = !cells_of.is_empty()
                && cells_of
                    .iter()
                    .all(|c| flag(c, "header") || c.get("span").is_some());
            if is_header && (header.is_some() || !rows.is_empty()) {
                m.x.loss(
                    row,
                    "table-header-row-demoted",
                    "Wrote a header row as an ordinary row in Markdown",
                );
            }
            let cells = table_cells(
                m,
                row,
                is_header,
                span_sources.get(index).map_or(&[], Vec::as_slice),
            )?;
            if is_header && header.is_none() && rows.is_empty() {
                header = Some(cells);
            } else {
                rows.push(cells);
            }
        }
    }
    let columns = list(node, "columns");
    let width = rows
        .iter()
        .map(Vec::len)
        .chain([columns.len(), header.as_ref().map_or(0, Vec::len)])
        .max()
        .unwrap_or(0);
    let line = |cells: &[String]| {
        let mut padded: Vec<&str> = cells.iter().map(String::as_str).collect();
        padded.resize(width.max(cells.len()), "");
        format!("| {} |", padded.join(" | "))
    };
    let fallback = if header.is_none() {
        body_aligns(node)
    } else {
        Vec::new()
    };
    let align = |at: usize| align_cell(columns.get(at), fallback.get(at).copied().flatten());
    let mut out = format!(
        "{}\n| {} |\n",
        line(header.as_deref().unwrap_or(&[])),
        (0..width).map(align).collect::<Vec<_>>().join(" | ")
    );
    for row in &rows {
        out.push_str(&line(row));
        out.push('\n');
    }
    out.push('\n');
    let caption = m.caption(node);
    captioned(m, node, out, caption, "\n\n")
}

pub(super) fn footnote_section(m: &mut State<'_, '_>, document: &Value) -> R {
    let mut definitions = HashMap::new();
    let live = m.x.live_notes.clone();
    for child in footnote_definitions(document, live.as_ref()) {
        let depth = std::mem::take(&mut m.x.link_depth);
        let body = blocks(m, children(child));
        m.x.link_depth = depth;
        let marker = format!("[^{}]: ", escape_html(sv(child, "key").unwrap_or("")));
        definitions.insert(std::ptr::from_ref(child), with_marker(&marker, &body?, 4));
    }
    if definitions.is_empty() && m.inline_notes.is_empty() {
        return Ok(String::new());
    }
    let mut out = String::new();
    let mut written_inline_notes = HashSet::new();
    let mut pending = vec![document];
    while let Some(node) = pending.pop() {
        let id = std::ptr::from_ref(node);
        if let Some(definition) = definitions.get(&id) {
            out.push_str(definition);
        } else if let Some((key, definition)) = m.inline_notes.get(&id) {
            out.push_str(definition);
            written_inline_notes.insert(key.clone());
        }
        let mut next = Vec::new();
        if let Some(map) = node.as_object() {
            for key in ["title", "children"] {
                if let Some(value) = map.get(key) {
                    note_children(value, &mut next);
                }
            }
            for (key, value) in map {
                if !matches!(key.as_str(), "title" | "children" | "pos" | "attrs") {
                    note_children(value, &mut next);
                }
            }
        }
        pending.extend(next.into_iter().rev());
    }
    append_unseen_inline_notes(m, &written_inline_notes, &mut out);
    Ok(out)
}

pub(super) fn append_unseen_inline_notes(
    m: &State<'_, '_>,
    written: &HashSet<String>,
    out: &mut String,
) {
    for (_, key, definition) in &m.inline_note_order {
        if !written.contains(key) {
            out.push_str(definition);
        }
    }
}

pub(super) fn note_children<'v>(value: &'v Value, out: &mut Vec<&'v Value>) {
    match value {
        Value::Array(items) => out.extend(items.iter().filter(|item| item.is_object())),
        Value::Object(_) => out.push(value),
        _ => {}
    }
}

pub(super) fn frontmatter(document: &Value) -> String {
    let Some(node) = children(document).iter().find(|c| ty(c) == "frontmatter") else {
        return String::new();
    };
    let value = sv(node, "value").unwrap_or("");
    let value = value.strip_suffix('\n').unwrap_or(value);
    let format = sv(node, "format").unwrap_or("");
    format!(
        "---{}\n{value}\n---\n\n",
        if format == "yaml" { "" } else { format }
    )
}

pub(super) const SLUG_CONTAINERS: [&str; 9] = [
    "section",
    "include",
    "block_quote",
    "div",
    "admonition",
    "directive",
    "list",
    "list_item",
    "footnote",
];

/// GFM's slug of the text of a heading: lower case, punctuation dropped, spaces as hyphens.
pub(super) fn slug_text(
    x: &Exporter<'_>,
    nodes: &[Value],
    note_keys: &HashMap<*const Value, String>,
) -> String {
    let mut out = String::new();
    for node in nodes {
        if ty(node) == "inline_footnote" {
            if let Some(key) = note_keys.get(&std::ptr::from_ref(node)) {
                let _ = write!(out, "[^{key}]");
            }
        } else if contains_inline_note(children(node)) {
            out.push_str(&slug_text(x, children(node), note_keys));
        } else {
            out.push_str(&gfm_heading_text(x, std::slice::from_ref(node)));
        }
    }
    out
}

pub(super) fn contains_inline_note(nodes: &[Value]) -> bool {
    nodes
        .iter()
        .any(|node| ty(node) == "inline_footnote" || contains_inline_note(children(node)))
}

pub(super) fn gfm_slug(
    x: &Exporter<'_>,
    heading: &Value,
    note_keys: &HashMap<*const Value, String>,
) -> String {
    static DROP: Re = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc} -]").ok());
    use unicode_normalization::UnicodeNormalization as _;
    let text: String = slug_text(x, children(heading), note_keys).nfc().collect();
    let lower = text.trim_matches([' ', '\t', '\n']).to_lowercase();
    match DROP.as_ref() {
        Some(r) => r.replace_all(&lower, "").replace(' ', "-"),
        None => lower.replace(' ', "-"),
    }
}

pub(super) fn holds_slug_heading(nodes: &[Value]) -> bool {
    nodes.iter().any(|child| {
        ty(child) == "heading"
            || (SLUG_CONTAINERS.contains(&ty(child)) && holds_slug_heading(children(child)))
    })
}

/// The GFM slug of each heading with an id, in document order, with GFM's numbering of repeats.
pub(super) fn heading_slugs(
    x: &Exporter<'_>,
    document: &Value,
    referenced_footnotes: &HashSet<&str>,
    note_keys: &HashMap<*const Value, String>,
) -> HashMap<String, String> {
    fn visit(
        x: &Exporter<'_>,
        nodes: &[Value],
        referenced_footnotes: &HashSet<&str>,
        note_keys: &HashMap<*const Value, String>,
        seen_footnotes: &mut HashSet<String>,
        slugs: &mut HashMap<String, String>,
        counts: &mut HashMap<String, usize>,
    ) {
        for child in nodes {
            if ty(child) == "footnote"
                && (!referenced_footnotes.contains(sv(child, "key").unwrap_or(""))
                    || !seen_footnotes.insert(sv(child, "key").unwrap_or("").to_string()))
            {
                continue;
            }
            if ty(child) == "heading" {
                let id = child
                    .get("attrs")
                    .and_then(|a| sv(a, "id"))
                    .or_else(|| sv(child, "generatedId"));
                let base = gfm_slug(x, child, note_keys);
                let seen = *counts.get(&base).unwrap_or(&0);
                counts.insert(base.clone(), seen + 1);
                if let Some(id) = id
                    && !slugs.contains_key(id)
                {
                    slugs.insert(
                        id.to_string(),
                        if seen == 0 {
                            base
                        } else {
                            format!("{base}-{seen}")
                        },
                    );
                }
            } else if SLUG_CONTAINERS.contains(&ty(child)) {
                visit(
                    x,
                    children(child),
                    referenced_footnotes,
                    note_keys,
                    seen_footnotes,
                    slugs,
                    counts,
                );
            }
        }
    }
    let mut slugs = HashMap::new();
    visit(
        x,
        children(document),
        referenced_footnotes,
        note_keys,
        &mut HashSet::new(),
        &mut slugs,
        &mut HashMap::new(),
    );
    slugs
}

/// Each node of the tree, with the footnote definition it sits in (none at the top level).
pub(super) fn each_owned_node<'v>(
    root: &'v Value,
    visit: &mut impl FnMut(&'v Value, Option<&'v Value>),
) {
    let mut pending: Vec<(&Value, Option<&Value>)> = vec![(root, None)];
    while let Some((node, owner)) = pending.pop() {
        if node.get("type").is_some() {
            visit(node, owner);
        }
        let inner = if ty(node) == "footnote" {
            Some(node)
        } else {
            owner
        };
        let Some(map) = node.as_object() else {
            continue;
        };
        for (key, value) in map {
            if key == "pos" || key == "attrs" {
                continue;
            }
            match value {
                Value::Array(items) => {
                    pending.extend(items.iter().filter(|i| i.is_object()).map(|i| (i, inner)));
                }
                Value::Object(_) => pending.push((value, inner)),
                _ => {}
            }
        }
    }
}

/// Only footnotes reached from visible content take part in heading numbering.
/// `refs` holds each footnote reference with the definition it sits in.
pub(super) fn visible_footnotes<'v>(
    document: &'v Value,
    live: Option<&HashSet<String>>,
    refs: &[(Option<&'v Value>, &'v str)],
) -> HashSet<&'v str> {
    let definitions: HashMap<&str, &Value> = footnote_definitions(document, live)
        .into_iter()
        .map(|def| (sv(def, "key").unwrap_or(""), def))
        .collect();
    if definitions.is_empty() {
        return HashSet::new();
    }
    let mut found = HashSet::new();
    let mut pending = Vec::new();
    let mut inside: HashMap<*const Value, Vec<&str>> = HashMap::new();
    for &(owner, key) in refs {
        match owner {
            None => {
                if found.insert(key) {
                    pending.push(key);
                }
            }
            Some(owner) => inside
                .entry(std::ptr::from_ref(owner))
                .or_default()
                .push(key),
        }
    }
    while let Some(key) = pending.pop() {
        let Some(&definition) = definitions.get(key) else {
            continue;
        };
        for &key in inside
            .get(&std::ptr::from_ref(definition))
            .into_iter()
            .flatten()
        {
            if found.insert(key) {
                pending.push(key);
            }
        }
    }
    found
}

/// The byte length of a list marker and the blanks after it (`[-+*]` or one
/// to nine digits and `.` or `)`, then at least one space or tab).
pub(super) fn fence_list_prefix(content: &str) -> Option<usize> {
    let bytes = content.as_bytes();
    let marker = match bytes.first()? {
        b'-' | b'+' | b'*' => 1,
        _ => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&digits) || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
    };
    let blanks = bytes
        .iter()
        .skip(marker)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    (blanks > 0).then_some(marker + blanks)
}

pub(super) fn advance_column(mut column: usize, prefix: &str) -> usize {
    for byte in prefix.bytes() {
        column = if byte == b'\t' {
            (column / 4 + 1) * 4
        } else {
            column + 1
        };
    }
    column
}

pub(super) fn fence_line(
    line: &str,
    allow_list: bool,
) -> Option<(char, usize, bool, usize, usize)> {
    let mut content = line;
    let mut quotes = 0;
    let mut column = 0;
    loop {
        let trimmed = content.trim_start_matches([' ', '\t']);
        column = advance_column(column, &content[..content.len() - trimmed.len()]);
        content = trimmed;
        if let Some(rest) = content.strip_prefix('>') {
            quotes += 1;
            column += 1;
            content = rest;
        } else if allow_list && let Some(end) = fence_list_prefix(content) {
            column = advance_column(column, &content[..end]);
            content = &content[end..];
        } else {
            break;
        }
    }
    let marker = content.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = content.chars().take_while(|c| *c == marker).count();
    (count >= 3).then(|| {
        (
            marker,
            count,
            content[count..].trim().is_empty(),
            quotes,
            column,
        )
    })
}

pub(super) fn collapse_blank_lines(text: &str) -> String {
    if !text.contains("\n\n\n") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    let mut open: Option<(char, usize, usize, usize)> = None;
    for line in text.split_inclusive('\n') {
        let candidate = line.trim_end_matches('\n');
        if let Some((marker, width, quotes, max_column)) = open {
            if let Some((found, count, empty_tail, depth, column)) = fence_line(candidate, false)
                && found == marker
                && count >= width
                && empty_tail
                && depth == quotes
                && column <= max_column
            {
                open = None;
            }
        } else if let Some((marker, width, _, quotes, column)) = fence_line(candidate, true) {
            open = Some((marker, width, quotes, column + 3));
        }
        for c in line.chars() {
            if c == '\n' {
                run += 1;
                if run > 2 && open.is_none() {
                    continue;
                }
            } else {
                run = 0;
            }
            out.push(c);
        }
    }
    out
}
