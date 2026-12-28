//! C2-W-088: the backticks of a text beside a node without a spelling take a backslash each (carve#8862).
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::{Carve, SourceLayout, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const FENCED: &str = "``[z](u)`c`";
const ESCAPED: &str = r"\`\`\[z](u)\`c\`";

fn lost() -> Value {
    comment("braced", "q %} r")
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn strong(value: &str) -> Value {
    block("strong", &json!([text(value)]))
}

/// `line` with the escaped text at each `E`.
fn source(line: &str) -> String {
    line.replace('E', ESCAPED)
}

#[test]
fn in_front_of_a_comment() {
    let blocks = [paragraph(&[text(FENCED), lost(), text("y")])];
    let losses = [(FIELD, "/0/1/value"), (FIELD, "/0/2/value")];
    check(&blocks, &source("E{% q %} r %}y\n"), &losses).expect("the tree is written");
}

#[test]
fn in_strong_text_and_behind_the_comment() {
    let blocks = [paragraph(&[strong("$`m`"), lost(), text("c` d")])];
    let losses = [(FIELD, "/0/1/value"), (FIELD, "/0/2/value")];
    check(&blocks, "*$\\`m\\`*{% q %} r %}c\\` d\n", &losses).expect("the tree is written");
}

#[test]
fn in_front_of_a_break_that_ends_the_paragraph() {
    let blocks = [paragraph(&[text(FENCED), soft()])];
    check(&blocks, &source("E\n"), &[(NODE, "/0/1")]).expect("the tree is written");
}

#[test]
fn in_a_list_item_and_in_a_split_text() {
    let line = paragraph(&[text("``[z](u)"), text("`c`"), lost()]);
    let item = block("list_item", &json!([line]));
    let list = json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [item]});
    let losses = [(FIELD, "/0/0/0/2/value")];
    check(&[list], &source("- E{% q %} r %}\n"), &losses).expect("the tree is written");
}

#[test]
fn in_a_caption() {
    let body = json!([paragraph(&[text("q")])]);
    let caption = block("caption", &json!([paragraph(&[text(FENCED), soft()])]));
    let quote = json!({"type": "block_quote", "children": body, "caption": caption});
    let losses = [(NODE, "/0/caption/0/1")];
    check(&[quote], &source("> q\n^ E\n"), &losses).expect("the tree is written");
}

#[test]
fn the_other_blocks_stay_as_they_are() {
    let blocks = [
        paragraph(&[text("a `b")]),
        paragraph(&[text(FENCED), lost()]),
        paragraph(&[text("c `d")]),
    ];
    let written = source("a `b\n\nE{% q %} r %}\n\nc `d\n");
    check(&blocks, &written, &[(FIELD, "/1/1/value")]).expect("the tree is written");
}

#[test]
fn a_code_span_of_the_tree_stays() {
    let code = json!({"type": "code", "value": "x"});
    let blocks = [paragraph(&[code, text(&format!(" {FENCED}")), lost()])];
    let losses = [(FIELD, "/0/2/value")];
    check(&blocks, &source("`x` E{% q %} r %}\n"), &losses).expect("the tree is written");
}

#[test]
fn the_report_of_another_block_holds_no_escape_back() {
    let other = [text("a"), comment("braced", "q `` %} r")];
    let blocks = [paragraph(&[text(FENCED), soft()]), paragraph(&other)];
    let losses = [(NODE, "/0/1"), (FIELD, "/1/1/value")];
    check(&blocks, &source("E\n\na{% q `` %} r %}\n"), &losses).expect("the tree is written");
}

/// C2-W-069: the form of a pair comes from what the comment leaves as text.
#[test]
fn the_pair_in_front_of_a_comment() {
    for (value, written) in [
        ("q %} r", "*m*{% q %} r %}c\n"),
        ("q %}r", "{*m*}{% q %}r %}c\n"),
        ("q %}\u{5D0}", "{*m*}{% q %}\u{5D0} %}c\n"),
    ] {
        let blocks = [paragraph(&[
            strong("m"),
            comment("braced", value),
            text("c"),
        ])];
        let losses = [(FIELD, "/0/1/value"), (FIELD, "/0/2/value")];
        check(&blocks, written, &losses).expect("the tree is written");
    }
    let blocks = [paragraph(&[strong("m"), comment("braced", "q"), text("c")])];
    check(&blocks, "{*m*}{% q %}c\n", &[]).expect("the tree is written");
}

#[test]
fn in_a_text_that_splits_its_paragraph() {
    let blocks = [paragraph(&[text(&format!("{FENCED}\n\ny"))])];
    check(&blocks, &source("E\n\ny\n"), &[(FIELD, "/0/0/value")]).expect("the tree is written");
}

#[test]
fn a_leaf_that_keeps_its_stray_span_keeps_its_spelling() {
    let code = |value| json!({"type": "code", "value": value});
    let joined = paragraph(&[code("q"), code("z"), text(" a `b")]);
    let alone = [joined.clone(), paragraph(&[text("x"), soft()])];
    let losses = [(NODE, "/0/1"), (NODE, "/1/1")];
    check(&alone, "`qz` a `b\n\nx\n", &losses).expect("the tree is written");
    let blocks = [joined, paragraph(&[text(FENCED), soft()])];
    check(&blocks, &source("`qz` a `b\n\nE\n"), &losses).expect("the tree is written");
}

#[test]
fn a_backslash_at_the_end_of_a_split_text() {
    for (parts, written) in [
        (["x\\", "a"], r"Ex\a"),
        (["x\\", "`a"], r"Ex\\\`a"),
        (["x\\\\", "a"], r"Ex\\\a"),
    ] {
        let whole = [paragraph(&[
            text(&format!("{FENCED}{}", parts.concat())),
            soft(),
        ])];
        check(&whole, &source(&format!("{written}\n")), &[(NODE, "/0/1")])
            .expect("the tree is written");
        let split = [paragraph(&[
            text(FENCED),
            text(parts[0]),
            text(parts[1]),
            soft(),
        ])];
        check(&split, &source(&format!("{written}\n")), &[(NODE, "/0/3")])
            .expect("the tree is written");
    }
}

fn written_table(rows: &[Value], options: &WriteOptions) -> String {
    let table = json!({"type": "table", "columns": [{"type": "table_column"}], "children": [block("table_body", &json!(rows))]});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree =
        decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("the tree is valid");
    let written = Carve::new().write_with_diagnostics(&tree, options);
    written.expect("the tree is written").source
}

fn row(inlines: &[Value]) -> Value {
    let cell = json!({"type": "table_cell", "header": false, "children": [block("cell_paragraph", &json!(inlines))]});
    block("table_row", &json!([cell]))
}

#[test]
fn an_aligned_table_counts_the_escapes() {
    let mut options = WriteOptions::default();
    options.align_tables = true;
    let written = written_table(&[row(&[text(FENCED), lost()]), row(&[text("x")])], &options);
    let blanks = " ".repeat(ESCAPED.len() + "{% q %} r %}".len());
    assert_eq!(
        written,
        source(&format!("| E{{% q %}} r %}} |\n| x{} |\n", &blanks[1..]))
    );
}

/// C2-L-020: the wrap place counts the bytes of the text without the escapes.
#[test]
fn a_recorded_wrap_behind_an_escape_stays() {
    let row_path = "/children/0/children/0/children/0";
    let cell = format!("{row_path}/children/0");
    let wrap = json!({"line": 1, "path": format!("{cell}/children/0/children/0"), "offset": FENCED.len() + 1});
    let grid = format!("| {FENCED} |\n+ b |\n");
    let nodes = json!([
        {"path": row_path, "startOffset": 0, "endOffset": grid.len() - 1, "continuationLines": 1},
        {"path": cell, "startOffset": 1, "endOffset": grid.len() - 2, "wraps": [wrap]},
    ]);
    let layout = json!({"version": 2, "encoding": "utf-8", "source": grid, "lineEndings": "lf", "bom": false,
        "nodes": nodes});
    let mut options = WriteOptions::default();
    options.layout =
        Some(SourceLayout::from_json(&layout.to_string()).expect("the record is JSON"));
    let written = written_table(&[row(&[text(&format!("{FENCED} b")), lost()])], &options);
    assert_eq!(written, source("| E |\n+ b{% q %} r %} |\n"));
}
