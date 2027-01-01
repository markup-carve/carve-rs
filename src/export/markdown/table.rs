//! Private Markdown export tables stage.

#[allow(clippy::wildcard_imports)]
use super::*;

fn cell_text<'v>(m: &mut State<'_, 'v>, cell: &'v Value, source: Option<&Source<'v>>) -> R {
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
fn cell_code_text(node: &Value) -> String {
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
fn escape_pipes(cell: &str) -> String {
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

fn table_cells<'v>(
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

struct Row<'v> {
    node: &'v Value,
    in_head: bool,
}

impl Row<'_> {
    /// Whether every cell is a header cell or a joining span mark.
    fn is_header(&self) -> bool {
        let cells = children(self.node);
        let heads = |cell: &Value| flag(cell, "header") || cell.get("span").is_some();
        !cells.is_empty() && cells.iter().all(heads)
    }

    /// A joining span mark holds no header flag, but with the header mark it makes its row a head row (C2-B-174).
    fn loses_header(&self) -> bool {
        self.in_head || children(self.node).iter().any(|cell| flag(cell, "header"))
    }
}

/// The rows of a table in order, comments left out.
fn rows_of(node: &Value) -> impl Iterator<Item = Row<'_>> {
    children(node)
        .iter()
        .filter(|section| ty(section) != "comment")
        .flat_map(|section| {
            let in_head = ty(section) == "table_head";
            let rows = children(section).iter();
            rows.map(move |node| Row { node, in_head })
        })
        .filter(|row| ty(row.node) != "comment")
}

/// A table without a header row: each column takes the alignment of its
/// first cell that has one, as 0.1 wrote it (carve#7146).
fn body_aligns(node: &Value) -> Vec<Option<&str>> {
    let mut aligns: Vec<Option<&str>> = Vec::new();
    for row in rows_of(node) {
        for (at, cell) in children(row.node).iter().enumerate() {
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
fn align_cell(column: Option<&Value>, fallback: Option<&str>) -> &'static str {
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
        let sources = converted.and_then(|table| table.sources.get(index));
        let sources = sources.map_or(&[][..], Vec::as_slice);
        if let Some(source) = sources.first().filter(|_| places_cells(converted)) {
            m.x.converting_cell(Some(NodeId::of(source.item)));
        }
        let is_header = row.is_header();
        if is_header && (header.is_some() || !rows.is_empty()) && row.loses_header() {
            m.x.loss(
                row.node,
                "table-header-row-demoted",
                "Wrote a header row as an ordinary row in Markdown",
            );
        }
        let cells = table_cells(m, row.node, is_header, converted, sources)?;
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
