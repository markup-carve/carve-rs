//! Private Markdown export blocks more stage.

use super::*;

pub(super) fn code_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> String {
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

pub(super) fn list_block<'v>(m: &mut State<'_, 'v>, node: &'v Value, mark: &str) -> R {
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
pub(super) fn item_content<'v>(
    m: &mut State<'_, 'v>,
    nodes: &'v [Value],
    tight: bool,
    mark: &str,
) -> R {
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

pub(super) fn cell_text<'v>(
    m: &mut State<'_, 'v>,
    cell: &'v Value,
    source: Option<&Source<'v>>,
) -> R {
    for host in source.iter().flat_map(|source| &source.captioned) {
        caption_loss(m, host);
    }
    let text = single_line(m, |m| match source.map(|source| &source.content) {
        Some(Content::Inlines(nodes)) => inlines(m, nodes),
        Some(Content::Blocks(blocks)) => cell_blocks(m, blocks.iter().copied()),
        _ => cell_blocks(m, children(cell)),
    })?;
    Ok(escape_pipes(trim_line(&text.replace(['\r', '\n'], " "))))
}

fn cell_blocks<'v>(m: &mut State<'_, 'v>, nodes: impl IntoIterator<Item = &'v Value>) -> R {
    let mut parts = Vec::new();
    for child in nodes {
        if ty(child) == "cell_paragraph" {
            parts.push(inlines(m, children(child))?);
        } else if ty(child) == "code_block" {
            parts.push(cell_code(m, child)?);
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
}

/// The text of a code block in a cell, with its caption behind it.
fn cell_code<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let code = cell_code_text(node);
    let Some(caption) = slot(node, "caption") else {
        return Ok(code);
    };
    caption_loss(m, node);
    let caption = caption_text(m, caption)?;
    let space = if code.is_empty() || caption.is_empty() {
        ""
    } else {
        " "
    };
    Ok(format!("{code}{space}{caption}"))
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

pub(super) fn table_cells<'v>(
    m: &mut State<'_, 'v>,
    row: &'v Value,
    is_header: bool,
    converted: Option<&Converted<'v>>,
    sources: &[Source<'v>],
) -> Result<Vec<String>, Error> {
    let mut cells = Vec::new();
    for (column, cell) in children(row).iter().enumerate() {
        let source = sources.get(column);
        if let Some(source) = source.filter(|_| places_cells(converted)) {
            m.x.converting_cell(Some(NodeId::of(source.item)));
        }
        let merged = source.filter(|source| matches!(source.content, Content::Span));
        if merged.is_some()
            || int(cell, "colspan").unwrap_or(1) > 1
            || int(cell, "rowspan").unwrap_or(1) > 1
        {
            m.x.loss(
                merged.map_or(cell, |source| source.item),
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
            cell_text(m, cell, source)?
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

pub(super) fn table<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    table_with_sources(m, node, None)
}

/// The table that the list table `node` was converted to.
pub(super) fn converted_table<'v>(
    m: &mut State<'_, 'v>,
    node: &'v Value,
    converted: Converted<'v>,
) -> R {
    let first = m.x.loss_count();
    let notes = m.inline_note_order.len();
    let outer = m.x.converting;
    if !converted.nested {
        m.x.converting = Some(Converting {
            table: NodeId::of(node),
            cell: None,
        });
    }
    let table = table_with_sources(m, converted.table, Some(&converted));
    m.x.converting = outer;
    m.x.reported_on_copies(first, |copies| converted.originals(copies));
    if m.inline_note_order.len() > notes {
        m.noted_tables.push(converted);
    }
    table
}

/// Whether losses stand at the cells of the list table; one in a cell reports at the cell around it.
fn places_cells(converted: Option<&Converted<'_>>) -> bool {
    converted.is_some_and(|table| !table.nested)
}

/// The first header row and the other rows, as the texts of their cells.
type Rows = (Option<Vec<String>>, Vec<Vec<String>>);

fn written_rows<'v>(
    m: &mut State<'_, 'v>,
    node: &'v Value,
    converted: Option<&Converted<'v>>,
) -> Result<Rows, Error> {
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (index, row) in rows_of(node).enumerate() {
        let cells_of = children(row);
        let sources = converted.and_then(|table| table.sources.get(index));
        let sources = sources.map_or(&[][..], Vec::as_slice);
        if let Some(source) = sources.first().filter(|_| places_cells(converted)) {
            m.x.converting_cell(Some(NodeId::of(source.item)));
        }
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
        let cells = table_cells(m, row, is_header, converted, sources)?;
        if is_header && header.is_none() && rows.is_empty() {
            header = Some(cells);
        } else {
            rows.push(cells);
        }
    }
    Ok((header, rows))
}

fn table_with_sources<'v>(
    m: &mut State<'_, 'v>,
    node: &'v Value,
    converted: Option<&Converted<'v>>,
) -> R {
    let (header, rows) = written_rows(m, node, converted)?;
    if places_cells(converted) {
        m.x.converting_cell(None);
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

pub(super) fn footnote_section<'v>(m: &mut State<'_, 'v>, document: &'v Value) -> R {
    let mut definitions = HashMap::new();
    for child in footnote_definitions(m.x) {
        let depth = std::mem::take(&mut m.x.link_depth);
        let body = blocks(m, children(child));
        m.x.link_depth = depth;
        let marker = format!("[^{}]: ", escape_html(sv(child, "key").unwrap_or("")));
        definitions.insert(NodeId::of(child), with_marker(&marker, &body?, 4));
    }
    if definitions.is_empty() && m.inline_notes.is_empty() {
        return Ok(String::new());
    }
    place_table_notes(m);
    let mut out = String::new();
    let mut written_inline_notes = HashSet::new();
    let mut pending = vec![document];
    while let Some(node) = pending.pop() {
        let id = NodeId::of(node);
        if let Some(definition) = definitions.get(&id) {
            out.push_str(definition);
        } else if let Some((key, definition)) = m.inline_notes.get(&id) {
            out.push_str(definition);
            written_inline_notes.insert(key.clone());
        }
        let mut next = Vec::new();
        if let Some(map) = node.as_object() {
            // The slots of a list table: its caption is written behind its rows.
            for key in ["title", "rows", "children"] {
                if let Some(value) = map.get(key) {
                    note_children(value, &mut next);
                }
            }
            for (key, value) in map {
                if !matches!(
                    key.as_str(),
                    "title" | "rows" | "children" | "pos" | "attrs"
                ) {
                    note_children(value, &mut next);
                }
            }
        }
        pending.extend(next.into_iter().rev());
    }
    append_unseen_inline_notes(m, &written_inline_notes, &mut out);
    Ok(out)
}

/// A note written from the copy in a list table stands where its original does.
fn place_table_notes(m: &mut State<'_, '_>) {
    for converted in std::mem::take(&mut m.noted_tables) {
        converted.each_copy(&mut |copy, original| {
            if ty(copy.node()) == "inline_footnote"
                && let Some(note) = m.inline_notes.remove(&copy)
            {
                m.inline_notes.insert(original, note);
            }
        });
    }
}

pub(super) fn append_unseen_inline_notes(
    m: &State<'_, '_>,
    written: &HashSet<String>,
    out: &mut String,
) {
    for (key, definition) in &m.inline_note_order {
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
    x: &Exporter<'v>,
    refs: &[(Option<&'v Value>, &'v str)],
) -> HashSet<&'v str> {
    let definitions: HashMap<&str, &Value> = footnote_definitions(x)
        .into_iter()
        .map(|def| (sv(def, "key").unwrap_or(""), def))
        .collect();
    if definitions.is_empty() {
        return HashSet::new();
    }
    let mut found = HashSet::new();
    let mut pending = Vec::new();
    let mut inside: HashMap<NodeId<'_>, Vec<&str>> = HashMap::new();
    for &(owner, key) in refs {
        match owner {
            None => {
                if found.insert(key) {
                    pending.push(key);
                }
            }
            Some(owner) => inside.entry(NodeId::of(owner)).or_default().push(key),
        }
    }
    while let Some(key) = pending.pop() {
        let Some(&definition) = definitions.get(key) else {
            continue;
        };
        for &key in inside.get(&NodeId::of(definition)).into_iter().flatten() {
            if found.insert(key) {
                pending.push(key);
            }
        }
    }
    found
}

/// GFM's slug of the text of a heading: lower case, punctuation dropped, spaces as hyphens.
fn gfm_slug(x: &Exporter<'_>, heading: NodeId<'_>) -> String {
    static DROP: Re = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc} -]").ok());
    use unicode_normalization::UnicodeNormalization as _;
    let text: String = gfm_heading_text(x, children(heading.node()))
        .nfc()
        .collect();
    let lower = text.trim_matches([' ', '\t', '\n']).to_lowercase();
    match DROP.as_ref() {
        Some(r) => r.replace_all(&lower, "").replace(' ', "-"),
        None => lower.replace(' ', "-"),
    }
}

/// Whether the export writes a heading in `nodes`.
pub(super) fn holds_slug_heading(nodes: &[Value]) -> bool {
    let mut found = SlugHeadings {
        line_blocks: true,
        ..SlugHeadings::default()
    };
    found.visit(nodes, Place::BODY);
    !found.source.is_empty() || !found.body.is_empty()
}

#[derive(Clone, Copy)]
enum Written {
    Body,
    Note,
    /// A cell and a caption are one line each: their headings get no anchor.
    Line,
}

/// Where the export writes the headings of some blocks.
#[derive(Clone, Copy)]
struct Place {
    written: Written,
    /// Whether a reference resolves to the headings: it does in the fallback of an extension, not in its children.
    resolves: bool,
}

impl Place {
    const BODY: Self = Self {
        written: Written::Body,
        resolves: true,
    };

    fn on_one_line(self) -> Self {
        Self {
            written: Written::Line,
            ..self
        }
    }
}

/// The headings whose containing block contributes to the rendered document.
#[derive(Default)]
struct SlugHeadings<'v> {
    /// Whether a table cell or a caption holds more than text, so that it can hold a heading.
    line_blocks: bool,
    /// The definitions that the export writes and the document uses.
    notes: HashSet<NodeId<'v>>,
    /// Every heading in source order.
    source: Vec<NodeId<'v>>,
    body: Vec<NodeId<'v>>,
    noted: Vec<NodeId<'v>>,
}

impl<'v> SlugHeadings<'v> {
    fn visit(&mut self, nodes: &'v [Value], place: Place) {
        for child in nodes {
            if ty(child) == "heading" {
                if place.resolves {
                    self.source.push(NodeId::of(child));
                }
                match place.written {
                    Written::Body => self.body.push(NodeId::of(child)),
                    Written::Note => self.noted.push(NodeId::of(child)),
                    Written::Line => {}
                }
            } else if ty(child) == "footnote" {
                if self.notes.contains(&NodeId::of(child)) {
                    let written = Written::Note;
                    self.visit(
                        children(child),
                        Place {
                            written,
                            ..Place::BODY
                        },
                    );
                }
            } else if self.line_blocks || ty(child) != "table" {
                self.visit_below(child, place);
            }
        }
    }

    /// Visits the blocks below `node` and those of its caption that the export writes.
    fn visit_below(&mut self, node: &'v Value, place: Place) {
        let line = place.on_one_line();
        let (blocks, inner) = match ty(node) {
            "block_extension" => {
                let fallback = list(node, "fallback");
                let resolves = place.resolves && !fallback.is_empty();
                match (list_table_rows(node), fallback) {
                    (Some(rows), _) => (children(rows.node()), Place { resolves, ..line }),
                    (None, []) => (children(node), Place { resolves, ..place }),
                    (None, fallback) => (fallback, place),
                }
            }
            "div" if list_table_rows(node).is_some() => (children(node), line),
            "table" => (children(node), line),
            "section"
            | "include"
            | "block_quote"
            | "div"
            | "admonition"
            | "directive"
            | "list"
            | "list_item"
            | "figure_group"
            | "definition_list"
            | "definition_description"
            | "table_head"
            | "table_body"
            | "table_foot"
            | "table_row"
            | "table_cell" => (children(node), place),
            _ => (&[][..], place),
        };
        self.visit(blocks, inner);
        // An expanded include writes the caption of its content.
        let expanded = ty(node) == "include" && node.get("children").is_some();
        if self.line_blocks
            && !expanded
            && let Some(caption) = slot(node, "caption")
        {
            self.visit(children(caption), line);
        }
    }
}

/// The anchors the written headings hold so far.
#[derive(Default)]
struct Anchors {
    taken: HashSet<String>,
    /// The last number tried for a repeated text.
    counts: HashMap<String, usize>,
}

impl Anchors {
    /// The anchor of the next heading: a repeat counts up until the anchor is free, as in 0.1.
    fn claim(&mut self, base: String) -> String {
        if self.taken.insert(base.clone()) {
            return base;
        }
        let count = self.counts.entry(base.clone()).or_default();
        loop {
            *count += 1;
            let mut anchor = base.clone();
            let _ = write!(anchor, "-{count}");
            if self.taken.insert(anchor.clone()) {
                return anchor;
            }
        }
    }
}

/// The GFM slug of each heading with an id, with GFM's numbering of repeats in
/// written order: the notes stand behind the body. An id used twice belongs to
/// the first heading of the source (C2-H-024).
pub(super) fn heading_slugs(
    x: &Exporter<'_>,
    used: &HashSet<&str>,
    line_blocks: bool,
) -> HashMap<String, String> {
    let notes = if used.is_empty() {
        Vec::new()
    } else {
        footnote_definitions(x)
    };
    let mut found = SlugHeadings {
        notes: notes
            .into_iter()
            .filter(|note| sv(note, "key").is_some_and(|key| used.contains(key)))
            .map(NodeId::of)
            .collect(),
        line_blocks,
        source: Vec::new(),
        body: Vec::new(),
        noted: Vec::new(),
    };
    found.visit(children(x.document), Place::BODY);
    let mut given = Anchors::default();
    let mut anchors = HashMap::new();
    for &heading in found.body.iter().chain(&found.noted) {
        anchors.insert(heading, given.claim(gfm_slug(x, heading)));
    }
    let mut slugs = HashMap::new();
    let mut claimed = HashSet::new();
    for heading in found.source {
        let node = heading.node();
        let id = node
            .get("attrs")
            .and_then(|a| sv(a, "id"))
            .or_else(|| sv(node, "generatedId"));
        if let Some(id) = id
            && claimed.insert(id)
            && let Some(anchor) = anchors.remove(&heading)
        {
            slugs.insert(id.to_string(), anchor);
        }
    }
    slugs
}
