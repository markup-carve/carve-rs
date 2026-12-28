//! C2-W-145 in the editor bridge: no `colspan` sets the number of cells or columns that a save or a load builds.
use carve::api::prosemirror::{ProseMirrorOptions, from_prosemirror, to_prosemirror};
use carve::api::{
    Carve, Error, ParseOptions, Tree, TreeReadOptions, WriteOptions, decode_tree, encode_tree,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

type Checked = Result<(), Error>;

const HUGE: u64 = 100_000_000;
const COUNT: &str = "/children/0/children/0/children/0/children/0/colspan";
const COLUMNS: &str = "/children/0/columns";

fn sized(text: &str, colspan: u64, rowspan: u64) -> Value {
    let text = json!({"type": "paragraph", "content": [{"type": "text", "text": text}]});
    json!({"type": "tableCell", "attrs": {"colspan": colspan, "rowspan": rowspan}, "content": [text]})
}

fn cell(text: &str, colspan: u64) -> Value {
    sized(text, colspan, 1)
}

fn row(cells: &[Value]) -> Value {
    json!({"type": "tableRow", "content": cells})
}

fn editor(rows: &[&[Value]], carve: &Value) -> Value {
    let rows: Vec<_> = rows.iter().map(|cells| row(cells)).collect();
    json!({"type": "doc", "content": [{"type": "table", "attrs": {"carve": carve}, "content": rows}]})
}

fn listed(count: usize) -> Value {
    json!({"columns": vec![json!({"type": "table_column"}); count]})
}

/// `| first |` with `marks` cells `| < |` behind it, and `last`.
fn line(first: &str, marks: usize, last: &str) -> String {
    format!("| {first} |{}{last}\n", " < |".repeat(marks))
}

fn wide() -> String {
    line("a", 999, " b |")
}

fn tree_of(doc: &Value) -> Result<Tree, Error> {
    Ok(from_prosemirror(&Carve::new(), doc, &ProseMirrorOptions::default())?.tree)
}

fn load(tree: &Tree) -> Result<Value, Error> {
    let doc = to_prosemirror(tree, &ProseMirrorOptions::default())?.json();
    Ok(serde_json::from_str(&doc).expect("editor JSON"))
}

fn load_source(source: &str) -> Result<Value, Error> {
    load(&Carve::new().parse(source, &ParseOptions::default())?)
}

fn value(tree: &Tree) -> Value {
    serde_json::from_str(&encode_tree(tree)).expect("tree JSON")
}

/// The cost of a save must not follow the count: one entry per column of `HUGE` takes gigabytes and minutes.
fn check(doc: &Value, source: &str, losses: &[&str]) -> Checked {
    let start = Instant::now();
    let (carve, options) = (Carve::new(), WriteOptions::default());
    let tree = tree_of(doc)?;
    let written = carve.write_with_diagnostics(&tree, &options)?;
    assert_eq!(written.source, source);
    let entries = written.diagnostics.iter();
    let entries: Vec<_> = entries
        .map(|entry| {
            (
                entry.code.as_str(),
                entry.path.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    let expected: Vec<_> = losses
        .iter()
        .map(|path| ("field-unspellable", *path))
        .collect();
    assert_eq!(entries, expected);
    match carve.write(&tree, &options) {
        Ok(plain) => assert!(losses.is_empty() && plain == source),
        Err(error) => assert!(!losses.is_empty() && matches!(error, Error::Write { .. })),
    }
    assert!(start.elapsed() < Duration::from_secs(60));
    Ok(())
}

fn first_table(doc: &mut Value) -> &mut Value {
    &mut doc["content"][0]
}

#[test]
fn a_save_writes_at_most_the_limit() -> Checked {
    let none = json!({});
    let one = |count| editor(&[&[cell("a", count), cell("b", 1)]], &none);
    check(&one(1_000), &wide(), &[])?;
    check(&one(1_001), &wide(), &[COUNT])?;
    check(&one(HUGE), &wide(), &[COUNT])?;
    // A tree holds no count above 2^53 - 1.
    for count in [(1 << 53) - 1, 1 << 53, u64::MAX] {
        check(&one(count), &wide(), &[COUNT])?;
    }
    Ok(())
}

#[test]
fn an_imported_table_and_listed_columns_have_the_same_limit() -> Checked {
    let cells = [cell("a", HUGE), cell("b", 1)];
    check(
        &editor(&[&cells], &json!({"$bareSpans": true})),
        &wide(),
        &[COUNT],
    )?;
    check(
        &editor(&[&cells], &listed(1_500)),
        &wide(),
        &[COLUMNS, COUNT],
    )?;
    // A deleted column leaves its entry behind, which is no loss below the limit.
    check(
        &editor(&[&[cell("a", 1), cell("b", 1)]], &listed(3)),
        "| a | b |\n",
        &[],
    )
}

#[test]
fn a_limited_count_stands_beside_other_spans() -> Checked {
    let none = json!({});
    let rows: [&[Value]; 2] = [
        &[cell("x", 3), cell("a", HUGE), cell("b", 1)],
        &[cell("c", 1_003), cell("d", 1)],
    ];
    check(
        &editor(&rows, &none),
        &format!("| x | < | < {}{}", wide(), line("c", 999, " d |")),
        &[
            "/children/0/children/0/children/0/children/1/colspan",
            "/children/0/children/0/children/1/children/0/colspan",
        ],
    )?;
    // The `^` cells of one column stand at one index of a valid tree, which a row without `<` cells would shift.
    let rows: [&[Value]; 3] = [
        &[cell("a", 1_001), sized("b", 1, 3)],
        &[cell("c", 1_001)],
        &[cell("d", 1_000), cell("e", 1)],
    ];
    let source = wide() + &line("c", 999, " ^ |") + &line("d", 999, " ^ | e |");
    check(
        &editor(&rows, &none),
        &source,
        &[
            COUNT,
            "/children/0/children/0/children/1/children/0/colspan",
        ],
    )
}

#[test]
fn the_tree_keeps_the_count_without_marks() -> Checked {
    let saved = |count, carve: &Value| {
        let tree = value(&tree_of(&editor(
            &[&[cell("a", count), cell("b", 1)]],
            carve,
        ))?);
        let table = &tree["children"][0];
        let cells = &table["children"][0]["children"][0]["children"];
        let length = |list: &Value| list.as_array().map_or(0, Vec::len);
        Ok::<_, Error>((
            length(&table["columns"]),
            length(cells),
            cells[0]["colspan"].as_u64(),
        ))
    };
    let none = json!({});
    assert_eq!(saved(HUGE, &none)?, (1_001, 2, Some(HUGE)));
    assert_eq!(saved(HUGE, &listed(1_500))?, (1_500, 2, Some(HUGE)));
    assert_eq!(saved(1_000, &none)?, (1_001, 1_001, Some(1_000)));
    Ok(())
}

#[test]
fn loaded_marks_have_no_limit_until_a_span_changes() -> Checked {
    let source = line("a", 1_499, " b |");
    let doc = load_source(&source)?;
    check(&doc, &source, &[])?;

    let mut edited = doc.clone();
    let first = &mut first_table(&mut edited)["content"][0]["content"][0];
    first["content"][0]["content"][0]["text"] = json!("A");
    check(&edited, &source.replace('a', "A"), &[])?;

    // A header toggle changes no span.
    let mut toggled = doc.clone();
    first_table(&mut toggled)["content"][0]["content"][1]["type"] = json!("tableHeader");
    check(&toggled, &source.replace("| b", "|= b"), &[])?;

    let mut added = doc;
    if let Some(rows) = first_table(&mut added)["content"].as_array_mut() {
        rows.push(row(&[cell("c", 1)]));
    }
    check(&added, &(wide() + "| c |\n"), &[COLUMNS, COUNT])
}

#[test]
fn an_edit_below_limits_the_loaded_marks_above() -> Checked {
    let mut doc = load_source(&(line("a", 1_000, "") + "| b | < | c |\n"))?;
    first_table(&mut doc)["content"][1]["content"][0]["attrs"]["colspan"] = json!(1);
    check(
        &doc,
        &(line("a", 999, "") + "| b | c |\n"),
        &[COLUMNS, COUNT],
    )
}

/// Two rows of a supplied tree: `a` over `rowspan` 2 beside `b`, then `c`, then `d`.
fn supplied(count: u64) -> Result<Tree, Error> {
    let cell = |text: &str| json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": [{"type": "text", "value": text}]}]});
    let mut first = cell("a");
    first["colspan"] = json!(count);
    first["rowspan"] = json!(2);
    let row = |cells: &[Value]| json!({"type": "table_row", "children": cells});
    let rows = [
        row(&[first, cell("b")]),
        row(&[cell("c")]),
        row(&[cell("d")]),
    ];
    let columns = vec![json!({"type": "table_column"}); 1_001];
    let table = json!({"type": "table", "columns": columns, "children": [{"type": "table_body", "children": rows}]});
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    decode_tree(&doc.to_string(), &TreeReadOptions::default())
}

#[test]
fn a_load_keeps_any_count_and_limits_the_padding() -> Checked {
    let huge = (1 << 53) - 1;
    for (count, last) in [
        (1_000, Value::Null),
        (1_001, json!(2)),
        (HUGE, json!(HUGE - 999)),
        (huge, json!(huge - 999)),
    ] {
        let tree = supplied(count)?;
        let doc = load(&tree)?;
        let rows = &doc["content"][0]["content"];
        let cells = |at: usize| {
            rows[at]["content"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
        };
        assert_eq!(cells(0).len(), 2);
        assert_eq!(cells(0)[0]["attrs"]["colspan"], json!(count));
        // The row span of `a` holds the other columns of this row.
        assert_eq!(cells(1).len(), 1);
        assert_eq!(cells(2).len(), 1_001);
        assert_eq!(cells(2)[1_000]["attrs"]["colspan"], last);
        assert_eq!(cells(2)[1_000]["attrs"]["carve"]["$pad"], json!(true));
        assert_eq!(value(&tree_of(&doc)?)["children"], value(&tree)["children"]);
    }
    Ok(())
}

#[test]
fn text_in_the_padding_is_one_cell() -> Checked {
    let mut doc = load(&supplied(1_500)?)?;
    let pad = &mut first_table(&mut doc)["content"][2]["content"][1_000];
    assert_eq!(pad["attrs"]["colspan"], json!(501));
    // Column commands change both counts of a cell.
    pad["attrs"]["colspan"] = json!(502);
    pad["content"] = cell("new", 1)["content"].clone();
    let saved = from_prosemirror(&Carve::new(), &doc, &ProseMirrorOptions::default())?;
    let row = &value(&saved.tree)["children"][0]["children"][0]["children"][2];
    assert_eq!(row["children"].as_array().map(Vec::len), Some(2));
    assert_eq!(row["children"][1].get("colspan"), None);
    Ok(())
}

/// The columns of cells and marks each have a padding cell; only those of a limited count share one.
#[test]
fn ordinary_columns_each_have_a_padding_cell() -> Checked {
    let doc = load_source(&format!("|{}\n| b |\n", " x |".repeat(2_001)))?;
    let cells = doc["content"][0]["content"][1]["content"].as_array();
    assert_eq!(cells.map(Vec::len), Some(2_001));
    Ok(())
}

/// A row span that ended above does not count for the width of a short row, as in the Tiptap kit.
#[test]
fn a_row_behind_an_ended_span_is_padded() -> Checked {
    let source = "| A | B |\n| X | ^ |\n| D |\n";
    let doc = load_source(source)?;
    let row = &doc["content"][0]["content"][2]["content"];
    assert_eq!(row.as_array().map(Vec::len), Some(2));
    assert_eq!(row[1]["attrs"]["carve"]["$pad"], json!(true));
    check(&doc, source, &[])
}

/// Marks that the editor document lists stay beside a higher count, and the count is reported.
#[test]
fn marks_below_the_count_are_put_back() -> Checked {
    let source = line("a", 1_499, " b |");
    let mut doc = load_source(&source)?;
    let row = &mut first_table(&mut doc)["content"][0];
    row["attrs"]["carve"]["$spanCounts"][0][0] = json!(HUGE);
    row["content"][0]["attrs"]["colspan"] = json!(HUGE);
    check(&doc, &source, &[COUNT])?;

    // With a changed cell type, the marks are no longer the loaded ones.
    first_table(&mut doc)["content"][0]["content"][1]["type"] = json!("tableHeader");
    check(&doc, &wide().replace("| b", "|= b"), &[COLUMNS, COUNT])
}

/// Rows with and without marks: each keeps what it had.
#[test]
fn a_loaded_table_keeps_marks_beside_plain_counts() -> Checked {
    let mark = json!({"type": "table_cell", "header": false, "span": "colspan", "children": []});
    let mut tree = value(&supplied(1_500)?);
    tree["children"][0]["children"][0]["children"][2]["children"] = {
        let mut first = tree["children"][0]["children"][0]["children"][2]["children"][0].clone();
        first["colspan"] = json!(2);
        json!([first, mark])
    };
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let doc = load(&tree)?;
    let saved = from_prosemirror(&Carve::new(), &doc, &ProseMirrorOptions::default())?;
    assert_eq!(value(&saved.tree)["children"], value(&tree)["children"]);
    assert!(saved.ignored.is_empty());
    Ok(())
}

/// The report names the `rowspan` of a wide cell only where the tree does not hold it.
#[test]
fn a_row_span_that_is_kept_is_not_reported_as_ignored() -> Checked {
    let ignored = |carve: &Value| {
        let rows: [&[Value]; 2] = [&[sized("a", 2, 2), cell("b", 1)], &[cell("c", 1)]];
        let doc = editor(&rows, carve);
        let saved = from_prosemirror(&Carve::new(), &doc, &ProseMirrorOptions::default())?;
        let ignored = saved.ignored.iter();
        Ok::<_, Error>(ignored.map(|i| i.attribute.clone()).collect::<Vec<_>>())
    };
    assert_eq!(ignored(&json!({}))?, ["rowspan"]);
    assert!(ignored(&json!({"$bareSpans": true}))?.is_empty());
    Ok(())
}
