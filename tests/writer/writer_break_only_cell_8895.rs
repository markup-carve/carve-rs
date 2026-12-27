//! C2-W-067 (carve#8895): a pipe table cell that holds nothing but soft breaks is written as an empty cell.
use carve::api::{Carve, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn text(value: &str) -> Value {
    json!({ "type": "text", "value": value })
}

fn breaks(count: usize) -> Value {
    json!(vec![json!({ "type": "soft_break" }); count])
}

fn cell(content: &Value, header: bool) -> Value {
    json!({ "type": "table_cell", "header": header,
        "children": [{ "type": "cell_paragraph", "children": content }] })
}

fn plain(value: &str) -> Value {
    cell(&json!([text(value)]), false)
}

/// The source of a table of `rows` behind `comments`, and the code and the path below the table of each loss.
fn write(comments: &[&str], rows: &[Vec<Value>], align_tables: bool) -> (String, Vec<String>) {
    let columns = rows[0].len();
    let comment = |value| json!({ "type": "comment", "form": "line", "value": value });
    let mut groups: Vec<_> = comments.iter().map(comment).collect();
    let rows: Vec<_> = rows
        .iter()
        .map(|cells| json!({ "type": "table_row", "children": cells }))
        .collect();
    groups.push(json!({ "type": "table_body", "children": rows }));
    write_groups(columns, &json!(groups), align_tables)
}

fn write_groups(columns: usize, groups: &Value, align_tables: bool) -> (String, Vec<String>) {
    let columns = vec![json!({ "type": "table_column" }); columns];
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": [
        { "type": "table", "columns": columns, "children": groups }
    ] });
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let mut options = WriteOptions::default();
    options.align_tables = align_tables;
    let result = Carve::new()
        .write_with_diagnostics(&tree, &options)
        .unwrap();
    let losses = result.diagnostics.iter().map(|loss| {
        let path = loss.path.as_deref().unwrap_or_default();
        let place = path.strip_prefix("/children/0").unwrap_or(path);
        format!("{} {}", loss.code, place.replace("/children", ""))
    });
    let losses = losses.collect();
    (result.source, losses)
}

fn lost(places: &[&str]) -> Vec<String> {
    let entry = |place: &&str| format!("structure-unspellable {place}");
    places.iter().map(entry).collect()
}

#[test]
fn a_cell_of_breaks_alone_is_empty_and_reports_each_break() {
    let one = || cell(&breaks(1), false);
    for (row, source, places) in [
        (vec![one()], "| |\n", &["/0/0/0/0/0"][..]),
        (vec![one(), plain("y")], "| | y |\n", &["/0/0/0/0/0"]),
        (
            vec![cell(&breaks(3), false), plain("y")],
            "| | y |\n",
            &["/0/0/0/0/0", "/0/0/0/0/1", "/0/0/0/0/2"],
        ),
        (
            vec![cell(&breaks(2), true), plain("y")],
            "|= | y |\n",
            &["/0/0/0/0/0", "/0/0/0/0/1"],
        ),
        (vec![one(), one()], "| | |\n", &["/0/0/0/0/0", "/0/0/1/0/0"]),
        (
            vec![one(), plain("`x`"), plain("`")],
            "| | \\`x\\` | ` |\n",
            &["/0/0/0/0/0"],
        ),
    ] {
        assert_eq!(write(&[], &[row], false), (source.into(), lost(places)));
        let again = Carve::new().format(source, &FormatOptions::default());
        assert_eq!(again.unwrap(), source);
    }
}

#[test]
fn an_aligned_table_pads_it_like_an_empty_cell() {
    let rows = [
        vec![cell(&breaks(2), false), plain("y")],
        vec![plain("b"), cell(&json!([]), false)],
    ];
    assert_eq!(write(&[], &rows, true).0, "|   | y |\n| b |   |\n");
}

#[test]
fn a_break_beside_a_text_keeps_its_space() {
    let soft = json!({ "type": "soft_break" });
    let row = vec![
        cell(&json!([soft, text("a")]), false),
        cell(&json!([text("a"), soft]), false),
    ];
    assert_eq!(write(&[], &[row], false).0, "|  a | a  |\n");
}

/// C2-W-117: the comments stand in front of the table in the source, which a lost break in a cell does not explain.
#[test]
fn a_comment_in_front_of_the_rows_is_reported_beside_a_break() {
    let row = || vec![cell(&breaks(1), false)];
    assert_eq!(
        write(&["z"], &[row()], false),
        ("%% z\n| |\n".into(), lost(&["/0", "/1/0/0/0/0"]))
    );
    // The first comment loses its last blank too, which the report of the whole comment covers.
    assert_eq!(
        write(&["z ", "y"], &[row()], false),
        (
            "%% z\n%% y\n| |\n".into(),
            lost(&["/0", "/1", "/2/0/0/0/0"])
        )
    );
}

/// A comment inside the first group of rows stands in front of the table too, but one behind a row does not.
#[test]
fn a_comment_inside_the_first_group_of_rows_is_reported() {
    let comment = |value: &str| json!({ "type": "comment", "form": "line", "value": value });
    let row = json!({ "type": "table_row", "children": [cell(&breaks(1), false)] });
    let groups = json!([
        comment("z "),
        { "type": "table_body", "children": [comment("y "), row, comment("x"), row] }
    ]);
    assert_eq!(
        write_groups(1, &groups, false),
        (
            "%% z\n%% y\n| |\n%% x\n| |\n".into(),
            lost(&["/0", "/1/0", "/1/1/0/0/0", "/1/3/0/0/0"])
        )
    );
}
