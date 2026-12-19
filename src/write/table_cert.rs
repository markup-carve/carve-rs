//! A certificate for a plain pipe table whose written rows cannot change on readback.
use super::super::state::Writer;
use crate::ast::Node as AstNode;
use crate::view::{Arr, V};
use crate::write::grammar::ch;

/// A plain pipe table whose emitted rows are their own read-back certificate.
/// The restricted alphabet cannot start a block or inline construct, and the
/// exact row spelling below fixes the table parser's cell boundaries.
macro_rules! plain_meta {
    ($n:expr) => {
        $n.attrs.is_none()
            && $n.data.is_none()
            && $n.dir.is_none()
            && $n.lang.is_none()
            && $n.metadata.is_none()
    };
}

pub(super) fn certifies_plain_rows(w: &Writer<'_>, group: Arr<'_>) -> bool {
    if w.align_tables
        || !w.abbreviations.is_empty()
        || !w.extensions.is_empty()
        || !w.sp.escapes.is_empty()
        || group.len() != 1
    {
        return false;
    }
    let Some(V::Node(AstNode::Table(table))) = group.first() else {
        return false;
    };
    certifies_plain_table(w, table)
}

fn certifies_plain_table(w: &Writer<'_>, table: &crate::ast::Table<'_>) -> bool {
    if !plain_meta!(table)
        || table.caption.is_some()
        || table.columns.is_empty()
        || !table.columns.iter().all(plain_column)
    {
        return false;
    }
    let (head, body) = match &*table.children {
        [AstNode::TableBody(body)] => (None, body),
        [AstNode::TableHead(head), AstNode::TableBody(body)]
            if plain_meta!(head) && !head.children.is_empty() =>
        {
            (Some(head), body)
        }
        _ => return false,
    };
    if !plain_meta!(body)
        || body.row_head_columns.is_some()
        || body.children.is_empty()
        || body.children.len() + head.map_or(0, |h| h.children.len()) != w.lines.len()
    {
        return false;
    }
    head.into_iter()
        .flat_map(|h| h.children.iter())
        .chain(body.children.iter())
        .zip(&w.lines)
        .all(|(node, written)| {
            let AstNode::TableRow(row) = node else {
                return false;
            };
            plain_row(row, table.columns.len(), written)
        })
}

fn plain_column(node: &AstNode<'_>) -> bool {
    let AstNode::TableColumn(c) = node else {
        return false;
    };
    plain_meta!(c) && c.align.is_none() && c.valign.is_none() && c.width.is_none()
}

fn plain_row(row: &crate::ast::TableRow<'_>, ncols: usize, written: &str) -> bool {
    if !plain_meta!(row) || row.children.len() != ncols {
        return false;
    }
    let Some(mut rest) = written.strip_prefix(ch::PIPE) else {
        return false;
    };
    for node in row.children.iter() {
        let AstNode::TableCell(cell) = node else {
            return false;
        };
        let Some(next) = plain_cell(cell, rest) else {
            return false;
        };
        rest = next;
    }
    rest.is_empty()
}

fn plain_cell_options(cell: &crate::ast::TableCell<'_>) -> bool {
    plain_meta!(cell)
        && cell.align.is_none()
        && cell.valign.is_none()
        && cell.span.is_none()
        && cell.colspan.is_none()
        && cell.rowspan.is_none()
        && cell.scope.is_none()
        && cell.header_ids.is_none()
}

fn plain_cell<'a>(cell: &crate::ast::TableCell<'_>, written: &'a str) -> Option<&'a str> {
    if !plain_cell_options(cell) || cell.children.len() != 1 {
        return None;
    }
    let AstNode::CellParagraph(paragraph) = cell.children.first()? else {
        return None;
    };
    if !plain_meta!(paragraph) || paragraph.children.len() > 1 {
        return None;
    }
    let value = match paragraph.children.first() {
        None => "",
        Some(AstNode::Text(t)) if plain_meta!(t) && !t.value.is_empty() => t.value,
        _ => return None,
    };
    if !plain_word(value) {
        return None;
    }
    consume_plain_cell(written, value, cell.header)
}

fn plain_word(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b' ')
        && !value.starts_with(' ')
        && !value.ends_with(' ')
        && !value.contains("  ")
}

fn consume_plain_cell<'a>(written: &'a str, value: &str, header: bool) -> Option<&'a str> {
    let prefix = if header { "= " } else { " " };
    let rest = written.strip_prefix(prefix)?.strip_prefix(value)?;
    let rest = if value.is_empty() {
        rest
    } else {
        rest.strip_prefix(' ')?
    };
    rest.strip_prefix(ch::PIPE)
}
