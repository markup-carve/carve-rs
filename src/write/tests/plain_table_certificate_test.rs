use super::*;

fn format_typed(src: &str) -> String {
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let pool = Pool::new();
    let (out, losses) = format_view(V::Doc(&doc), &pool, Some(src), &Settings::default());
    assert_eq!(losses.len(), 0);
    out
}

#[test]
fn ordinary_rows_need_no_repair_parse() {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let pairs_before = PAIR_SCANS.with(std::cell::Cell::get);
    let output = format_typed("|alpha|beta|\n|7|x|\n");
    assert_eq!(output, "| alpha | beta |\n| 7 | x |\n");
    assert_eq!(REPAIR_PARSES.with(std::cell::Cell::get) - before, 0);
    assert_eq!(PAIR_SCANS.with(std::cell::Cell::get) - pairs_before, 0);
}

#[test]
fn marked_cells_keep_the_repair_parse() {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let output = format_typed("|*alpha*|beta|\n");
    assert_eq!(output, "| *alpha* | beta |\n");
    assert!(REPAIR_PARSES.with(std::cell::Cell::get) > before);
}

#[test]
fn explicit_empty_text_keeps_the_repair_parse() {
    use crate::ast::{
        CellParagraph, Document, Node, Table, TableBody, TableCell, TableColumn, TableRow, Text,
    };

    let arena = crate::Arena::new();
    let text = Node::Text(arena.alloc(Text::default()));
    let paragraph = Node::CellParagraph(arena.alloc(CellParagraph {
        children: arena.one(text),
        ..CellParagraph::default()
    }));
    let cell = Node::TableCell(arena.alloc(TableCell {
        children: arena.one(paragraph),
        ..TableCell::default()
    }));
    let row = Node::TableRow(arena.alloc(TableRow {
        children: arena.one(cell),
        ..TableRow::default()
    }));
    let body = Node::TableBody(arena.alloc(TableBody {
        children: arena.one(row),
        ..TableBody::default()
    }));
    let table = Node::Table(arena.alloc(Table {
        children: arena.one(body),
        columns: arena.one(Node::TableColumn(arena.alloc(TableColumn::default()))),
        ..Table::default()
    }));
    let doc = Document {
        ast_version: "3.0",
        children: arena.one(table),
        ..Document::default()
    };
    let pool = Pool::new();
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let _ = format_view(V::Doc(&doc), &pool, None, &Settings::default());
    assert!(REPAIR_PARSES.with(std::cell::Cell::get) > before);
}

#[test]
fn zero_cell_row_keeps_its_closing_pipe() {
    let mut doc = parse_plain("||\n").unwrap_or_default();
    if let Some(row_children) = doc.pointer_mut("/children/0/children/0/children/0/children") {
        *row_children = serde_json::json!([]);
    }
    let (out, losses) = write_value(&doc, &Settings::default());
    assert_eq!(out, "||\n");
    assert!(losses.iter().any(|e| e.code == "structure-unspellable"));
}
