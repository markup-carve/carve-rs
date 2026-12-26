//! C2-L-035: a row whose generated continuation rows would hold more than 10,000 empty cells writes their breaks as
//! spaces (carve#8807). C2-W-088: the texts behind a lost break or blank of a cell keep their escapes (carve#8805).

use carve::api::{
    Carve, FormatOptions, ImportFormat, ImportOptions, ParseOptions, TreeReadOptions, WriteOptions,
    WriteResult, decode_tree,
};
use serde_json::{Value, json};

const TOKENS: [&str; 9] = [
    "*x*", "[z](u)", "#t", "~s~", "^[n]", "`c`", "{=h=}", "/e/", "<http://a.b/>",
];

fn text(value: &str) -> Value {
    json!({ "type": "text", "value": value })
}

fn hard() -> Value {
    json!({ "type": "hard_break" })
}

fn soft() -> Value {
    json!({ "type": "soft_break" })
}

fn cell(children: &[Value]) -> Value {
    json!({ "type": "table_cell", "header": false,
        "children": [{ "type": "cell_paragraph", "children": children }] })
}

fn document(block: &Value) -> Value {
    json!({ "type": "document", "astVersion": "3.0", "children": [block] })
}

fn table_of(rows: &[Vec<Value>]) -> Value {
    let columns = vec![json!({ "type": "table_column" }); rows[0].len()];
    let rows: Vec<_> = rows
        .iter()
        .map(|cells| json!({ "type": "table_row", "children": cells }))
        .collect();
    document(&json!({ "type": "table", "columns": columns,
        "children": [{ "type": "table_body", "children": rows }] }))
}

fn table(row: &[Vec<Value>]) -> Value {
    table_of(&[row.iter().map(|nodes| cell(nodes)).collect()])
}

fn breaks(count: usize) -> Vec<Value> {
    let mut nodes = vec![text("a")];
    for _ in 0..count {
        nodes.extend([hard(), text("a")]);
    }
    nodes
}

fn blank(count: usize) -> Vec<Vec<Value>> {
    vec![vec![json!({ "type": "code", "value": "v" })]; count]
}

fn write(tree: &Value) -> WriteResult {
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
}

fn continuation_rows(source: &str) -> usize {
    source.lines().filter(|line| line.starts_with('+')).count()
}

/// The continuation rows and the lost nodes.
fn written(row: &[Vec<Value>]) -> (usize, usize) {
    let result = write(&table(row));
    (continuation_rows(&result.source), result.diagnostics.len())
}

fn import(html: &str) -> (String, Vec<String>) {
    let options = ImportOptions::new(ImportFormat::Html);
    let result = Carve::new().import_document(html, &options).unwrap();
    let codes = result.diagnostics.iter().map(|d| d.code.to_string());
    (result.source, codes.collect())
}

#[test]
fn a_row_keeps_ten_thousand_empty_cells_and_is_joined_above_them() {
    let first = |empty| [vec![breaks(100)], blank(empty)].concat();
    assert_eq!(written(&first(100)), (100, 0));
    assert_eq!(written(&first(101)), (0, 100));
    let last = [blank(101), vec![breaks(100)]].concat();
    assert_eq!(written(&last), (0, 100));
}

#[test]
fn a_cell_filled_by_a_break_is_not_empty() {
    let row = |empty| [vec![breaks(101), breaks(101)], blank(empty)].concat();
    assert_eq!(written(&row(99)), (101, 0));
    assert_eq!(written(&row(100)), (0, 202));
}

#[test]
fn a_soft_break_is_no_content_behind_a_hard_break() {
    let nodes = [breaks(99), vec![hard(), soft()]].concat();
    assert_eq!(written(&[vec![nodes], blank(101)].concat()), (99, 1));
}

#[test]
fn the_breaks_of_a_ruby_in_a_cell_with_blocks_count() {
    let ruby = json!({ "type": "ruby", "pairs": [
        { "type": "ruby_pair", "base": breaks(200), "annotation": [text("r")] }] });
    let blocks = json!({ "type": "table_cell", "header": false, "children": [
        { "type": "paragraph", "children": [ruby] },
        { "type": "paragraph", "children": [text("y")] }] });
    let mut row = vec![blocks];
    row.extend(blank(200).iter().map(|nodes| cell(nodes)));
    assert_eq!(continuation_rows(&write(&table_of(&[row])).source), 0);
}

#[test]
fn the_columns_of_a_span_count() {
    let rows = |columns: usize| {
        let content = "<br>a".repeat(100);
        let html = format!("<table><tr><td colspan=\"{columns}\">a{content}</td></tr></table>");
        continuation_rows(&import(&html).0)
    };
    assert_eq!(rows(101), 100);
    assert_eq!(rows(102), 0);
}

#[test]
fn the_other_rows_stay_and_no_mark_is_split() {
    let strong = json!({ "type": "strong", "children": [text("b"), hard(), text("c")] });
    let row = |nodes: Vec<Value>| -> Vec<Value> {
        let cells = [vec![nodes], blank(101)].concat();
        cells.iter().map(|nodes| cell(nodes)).collect()
    };
    let source = write(&table_of(&[
        row([breaks(100), vec![strong, hard()]].concat()),
        row(vec![text("d"), hard(), text("e")]),
    ]))
    .source;
    let lines: Vec<_> = source.lines().collect();
    assert!(lines[0].contains("{*b c*}\\ "), "{}", lines[0]);
    assert!(lines[1].starts_with("| d\\ |"), "{}", lines[1]);
    assert!(lines[2].starts_with("+ e |"), "{}", lines[2]);
}

#[test]
fn the_continuation_rows_of_a_source_stay_and_those_of_a_bare_tree_do_not() {
    let source = format!(
        "| a\\ |{}\n{}+ a |\n",
        " |".repeat(101),
        "+ a\\ |\n".repeat(99)
    );
    let carve = Carve::new();
    let formatted = carve
        .format_with_diagnostics(&source, &FormatOptions::default())
        .unwrap();
    assert_eq!(continuation_rows(&formatted.source), 100);
    let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
    let bare: Value = serde_json::from_str(tree.json()).unwrap();
    assert_eq!(continuation_rows(&write(&bare).source), 0);
}

#[test]
fn the_imported_cell_of_the_report_keeps_its_escapes() {
    let (source, codes) =
        import("<table><tr><td><b>Bob<br></b> <i>CEO</i> #tag *x* [z](u)</td></tr></table>");
    assert_eq!(source, "| *Bob*\\ |\n+ /CEO/ \\#tag \\*x* \\[z](u) |\n");
    assert_eq!(codes, ["structure-unspellable", "field-unspellable"]);
}

#[test]
fn every_text_behind_the_break_stays_text() {
    let comment = json!({ "type": "comment", "form": "braced", "value": "c" });
    let gaps = [
        vec![],
        vec![text(" ")],
        vec![comment.clone()],
        vec![text("\t"), comment, text(" ")],
    ];
    for gap in &gaps {
        for kind in ["emphasis", "strong", "strike", "small_caps", "inline_footnote"] {
            let mut nodes = vec![json!({ "type": kind, "children": [text("Bob"), hard()] })];
            nodes.extend(gap.iter().cloned());
            for token in TOKENS {
                nodes.push(json!({ "type": "emphasis", "children": [text("E")] }));
                nodes.push(text(&format!(" {token} .")));
            }
            let paragraph = document(&json!({ "type": "paragraph", "children": nodes }));
            for tree in [table(&[nodes.clone(), vec![text("y")]]), paragraph] {
                let source = write(&tree).source;
                let read = Carve::new()
                    .parse(&source, &ParseOptions::default())
                    .unwrap();
                for token in TOKENS {
                    let value = format!("\" {token} .\"");
                    assert!(read.json().contains(&value), "{kind} {token}: {source}");
                }
            }
        }
    }
}

#[test]
fn a_lost_break_is_reported_once() {
    let strong = json!({ "type": "strong", "children": [text("s")] });
    let comment = json!({ "type": "comment", "form": "line", "value": "c" });
    for (nodes, source, losses) in [
        (
            vec![text("B"), soft(), strong, text(" #a *b* c")],
            "| B *s* \\#a \\*b* c | y |\n",
            1,
        ),
        (
            vec![text("B"), comment, hard(), text("#a *b* c")],
            "| B %% c\\ | y |\n+ \\#a \\*b* c | |\n",
            2,
        ),
        (vec![text("a"), soft()], "| a  | y |\n", 1),
        (vec![soft(), text("x")], "|  x | y |\n", 1),
    ] {
        let result = write(&table(&[nodes, vec![text("y")]]));
        assert_eq!(result.source, source);
        assert_eq!(result.diagnostics.len(), losses, "{source}");
    }
}
