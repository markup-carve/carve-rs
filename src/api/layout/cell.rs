//! Physical fragments and wrap records of a joined cell.
use super::{Row, V, Wrap, continuation_lines, line_end, line_start};

/// Each fragment of a joined cell that is not empty: its source range, line, row and covered
/// column.
fn cell_fragments(
    source: &str,
    origin: &crate::block::table::Cell,
    rows: &[Row],
    home: usize,
) -> Vec<((usize, usize), usize, usize, usize)> {
    let mut kept = Vec::new();
    let mut at = home;
    let mut counted: Option<(usize, usize, usize)> = None;
    for (index, piece) in origin.pieces.iter().enumerate() {
        // A piece moved in from a span mark can stand in a row below the cell's own.
        if rows[at].start > piece.start {
            at = home;
        }
        while at + 1 < rows.len() && rows[at].end < piece.start {
            at += 1;
        }
        let text = source.get(piece.start..piece.end).unwrap_or("");
        let trimmed = text.trim_start_matches([' ', '\t']);
        let start = piece.start + text.len() - trimmed.len();
        let end = start + trimmed.trim_end_matches([' ', '\t']).len();
        if start == end {
            continue;
        }
        // The pieces of one row mostly stand in source order, so each count goes on from the line of the last piece.
        let (from, before) = match counted {
            Some((row, start, line)) if row == at && start <= piece.start => (start, line),
            _ => (rows[at].start, 0),
        };
        let line = before + continuation_lines(source, from, piece.start);
        counted = Some((at, line_start(source, piece.start), line));
        let col = origin.piece_cols.get(index).copied().unwrap_or(0);
        kept.push(((start, end), line, at - home, col));
    }
    kept
}

pub(super) struct CellEntry {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) wraps: Vec<Wrap>,
    pub(super) fragments: Vec<(usize, usize)>,
}

/// The range and wraps of a joined cell's entry; `None` for a cell with no wrap.
pub(super) fn cell_entry(
    source: &str,
    origin: &crate::block::table::Cell,
    rows: &[Row],
    home: usize,
    node: V<'_>,
) -> Option<CellEntry> {
    if !origin.joined {
        return None;
    }
    let kids = node.at("children").item(0).at("children").as_array()?;
    if kids.is_empty() {
        return None;
    }
    let spans_rows = node.at("rowspan").as_u64().unwrap_or(1) > 1;
    let spans_columns = node.at("colspan").as_u64().unwrap_or(1) > 1;
    let kept = cell_fragments(source, origin, rows, home);
    let ranges: Vec<(usize, usize)> = kept.iter().map(|k| k.0).collect();
    let kids: Vec<V<'_>> = kids.iter().collect();
    let located = crate::write::locate_wraps(source, &ranges, &kids);
    let mut wraps = Vec::new();
    for (n, &(_, line, row, col)) in kept.iter().enumerate() {
        if line == 0 {
            continue;
        }
        // C2-L-021: a cell whose first fragment stands in a continuation row starts there, at its
        // first inline whatever its type; a later one at its joining space (C2-L-020).
        let Some((child, offset)) = (match n.checked_sub(1) {
            None => Some((0, 0)),
            Some(m) => located.get(m).copied().flatten(),
        }) else {
            continue;
        };
        // C2-L-020: a wrap in a cell that spans rows names the row of its fragment, and one in a
        // cell over several columns its covered column, the cell's own being 0.
        wraps.push(Wrap {
            line,
            child,
            offset,
            row: spans_rows.then_some(row),
            col: spans_columns.then_some(col),
        });
    }
    if wraps.is_empty() {
        return None;
    }
    // C2-L-048: by line, those of one line by row, and those of one row by col.
    if spans_rows || spans_columns {
        wraps.sort_by_key(|w| (w.line, w.row, w.col));
    }
    // C2-L-013: the range ends at the last piece in the source.
    let last = origin
        .pieces
        .iter()
        .map(|p| p.end)
        .max()
        .unwrap_or(origin.end);
    let cell_end = source[last..line_end(source, last)]
        .find('|')
        .map_or(last, |n| last + n);
    Some(CellEntry {
        start: origin.start,
        end: cell_end.max(origin.end),
        wraps,
        fragments: ranges,
    })
}
