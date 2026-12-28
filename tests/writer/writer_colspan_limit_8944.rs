//! C2-W-145, C2-W-117: a `colspan` that no mark cell gives is written as at most 1,000 columns, and a count above that
//! is reported (carve#8944).
use crate::tree_losses::{FIELD, NODE, check, hard, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const FIRST: &str = "/0/0/0/0/colspan";

fn cell(content: &[Value]) -> Value {
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": content}]})
}

fn with(mut cell: Value, field: &str, value: impl Into<Value>) -> Value {
    cell[field] = value.into();
    cell
}

fn a(colspan: u64) -> Value {
    with(cell(&[text("a")]), "colspan", colspan)
}

fn b() -> Value {
    cell(&[text("b")])
}

fn mark() -> Value {
    json!({"type": "table_cell", "header": false, "span": "colspan", "children": []})
}

fn group(kind: &str, rows: &[&[Value]]) -> Value {
    let rows: Vec<_> = rows
        .iter()
        .map(|cells| json!({"type": "table_row", "children": cells}))
        .collect();
    json!({"type": kind, "children": rows})
}

fn table(columns: usize, groups: &[Value]) -> Value {
    let columns = vec![json!({"type": "table_column"}); columns];
    json!({"type": "table", "columns": columns, "children": groups})
}

fn body(columns: usize, rows: &[&[Value]]) -> Value {
    table(columns, &[group("table_body", rows)])
}

/// `first`, with `marks` cells `| < |` behind it.
fn row(first: &str, marks: usize, last: &str) -> String {
    format!("| {first} |{}{last}\n", " < |".repeat(marks))
}

/// CC-9486: the limit itself is no loss.
#[test]
fn a_colspan_at_the_limit_is_written_in_full() -> Result<(), Error> {
    check(
        &[body(1001, &[&[a(1_000), b()]])],
        &row("a", 999, " b |"),
        &[],
    )
}

/// CC-9487, CC-9488, CC-9493, and the highest count that a tree can hold.
#[test]
fn a_colspan_above_the_limit_is_written_as_the_limit_and_reported() -> Result<(), Error> {
    for count in [1_001, 5_000, 100_000_000, (1 << 53) - 1] {
        check(
            &[body(1001, &[&[a(count), b()]])],
            &row("a", 999, " b |"),
            &[(FIELD, FIRST)],
        )?;
    }
    Ok(())
}

/// C2-W-134: `write` has no report to give the lost count in.
#[test]
fn write_refuses_a_colspan_above_the_limit() -> Result<(), Error> {
    let written = |count| {
        let tree = json!({"type": "document", "astVersion": "3.0", "children": [body(1001, &[&[a(count), b()]])]});
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
        Carve::new().write(&tree, &WriteOptions::default())
    };
    assert_eq!(written(1_000)?, row("a", 999, " b |"));
    assert!(matches!(written(1_001), Err(Error::Write { .. })));
    Ok(())
}

/// CC-9489.
#[test]
fn columns_of_the_supplied_count_are_reported_in_front() -> Result<(), Error> {
    check(
        &[body(1002, &[&[a(1_001), b()]])],
        &row("a", 999, " b |"),
        &[(FIELD, "/0/columns"), (FIELD, FIRST)],
    )
}

/// CC-9490.
#[test]
fn marks_of_the_tree_have_no_limit() -> Result<(), Error> {
    let mut cells = vec![a(1_501)];
    cells.resize(1_501, mark());
    check(&[body(1501, &[&cells])], &row("a", 1_500, ""), &[])
}

/// CC-9491.
#[test]
fn both_counts_of_a_cell_are_reported() -> Result<(), Error> {
    let first = with(a(1_001), "rowspan", 2);
    check(
        &[body(1001, &[&[first, b()], &[cell(&[text("c")])]])],
        &(row("a", 999, " b |") + "| c |\n"),
        &[(FIELD, FIRST), (FIELD, "/0/0/0/0/rowspan")],
    )
}

/// CC-9492.
#[test]
fn a_row_span_takes_its_mark_at_the_written_column() -> Result<(), Error> {
    let head = [with(a(1_001), "header", true), with(b(), "header", true)];
    let first = [a(1_001), with(b(), "rowspan", 2)];
    let groups = [
        group("table_head", &[&head]),
        group("table_body", &[&first, &[a(1_000)]]),
    ];
    let head = format!("|= a |{}= b |\n", "= < |".repeat(999));
    check(
        &[table(1001, &groups)],
        &(head + &row("a", 999, " b |") + &row("a", 999, " ^ |")),
        &[(FIELD, FIRST), (FIELD, "/0/1/0/0/colspan")],
    )
}

/// CC-9494: ten rows of 1,001 columns stay below the 10,000 empty cells of C2-L-035, and the supplied count does not.
#[test]
fn the_limit_of_a_row_counts_the_written_columns() -> Result<(), Error> {
    let broken = |value: &str| -> Vec<Value> {
        let more = (0..10).flat_map(|_| [hard(), text(value)]);
        std::iter::once(text(value)).chain(more).collect()
    };
    let first = with(cell(&broken("a")), "colspan", 5_000);
    let blank = " |".repeat(999);
    let mut source = row("a\\", 999, " b\\ |");
    source.push_str(&format!("+ a\\ |{blank} b\\ |\n").repeat(9));
    source.push_str(&format!("+ a |{blank} b |\n"));
    check(
        &[body(1001, &[&[first, cell(&broken("b"))]])],
        &source,
        &[(FIELD, FIRST)],
    )
}

/// Each cell has the limit of its own, in every group and below any block.
#[test]
fn each_cell_has_its_own_limit() -> Result<(), Error> {
    let quote = |table: Value| json!({"type": "block_quote", "children": [table]});
    let cells = [a(100_000_000), a(2), a(100_000_000)];
    let source = format!("| a |{0} a | < | a |{0}\n", " < |".repeat(999));
    check(
        &[quote(body(2002, &[&cells]))],
        &format!("> {source}"),
        &[(FIELD, "/0/0/0/0/0/colspan"), (FIELD, "/0/0/0/0/2/colspan")],
    )
}

/// A table in a cell is written as text, whatever its counts.
#[test]
fn a_table_in_a_cell_takes_no_marks() -> Result<(), Error> {
    let outer = |colspan| {
        let inner =
            json!({"type": "table_cell", "header": false, "children": [body(1, &[&[a(colspan)]])]});
        body(1, &[&[inner]])
    };
    let lost = ["", "/0/0", "/0/0/0", "/0/0/0/0", "/0/0/0/0/0"].map(|at| format!("/0/0/0/0{at}"));
    let lost: Vec<_> = lost.iter().map(|at| (NODE, &**at)).collect();
    check(&[outer(2)], "| a |\n", &lost)?;
    check(&[outer(100_000_000)], "| a |\n", &lost)
}

/// A loss in the row takes the repair of the table, which counts the columns again.
#[test]
fn a_loss_beside_the_cell_keeps_the_limit() -> Result<(), Error> {
    let lost = cell(&[json!({"type": "link", "href": "a`b", "children": [text("x")]})]);
    let cells = |count| [a(count), lost.clone(), cell(&[text("`c` ^[n]")])];
    let source = row("a", 999, r" [x](a`b) | \`c` \^[n] |");
    let losses = [
        (FIELD, "/0/columns"),
        (FIELD, FIRST),
        (NODE, "/0/0/0/1/0"),
        (NODE, "/0/0/0/2"),
    ];
    let at_limit = [losses[0], losses[2], losses[3]];
    check(&[body(1002, &[&cells(1_000)])], &source, &at_limit)?;
    check(&[body(1002, &[&cells(100_000_000)])], &source, &losses)
}

/// A `^` stands in one column, whatever count it has.
#[test]
fn the_count_of_a_mark_is_no_width_of_the_repair() -> Result<(), Error> {
    let lost = cell(&[json!({"type": "link", "href": "a`b", "children": [text("x")]})]);
    let up = json!({"type": "table_cell", "header": false, "span": "rowspan", "colspan": 100_000_000, "children": []});
    let first = [
        with(cell(&[text("a")]), "rowspan", 2),
        b(),
        cell(&[text("c")]),
    ];
    check(
        &[body(3, &[&first, &[up, lost, cell(&[text("`c` ^[n]")])]])],
        "| a | b | c |\n| ^ | [x](a`b) | \\`c` \\^[n] |\n",
        &[(NODE, "/0/0/1/1/0"), (NODE, "/0/0/1/2")],
    )
}

/// C2-X-023: the fallback of an extension is written only where the extension has no source.
#[test]
fn a_fallback_that_is_not_written_loses_no_count() -> Result<(), Error> {
    let fallback = |cells: &[Value]| {
        let tables = [body(1001, &[cells, &[cell(&[text("c")])]])];
        json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [], "fallback": tables})
    };
    let cells = [with(a(1_001), "rowspan", 2), b()];
    let source = json!({"form": "fence", "name": "demo", "body": "x\n"});
    check(
        &[with(fallback(&cells), "source", source)],
        "```demo\nx\n```\n",
        &[],
    )?;
    check(
        &[fallback(&cells)],
        &(row("a", 999, " b |") + "| c |\n"),
        &[
            (NODE, "/0"),
            (FIELD, "/0/fallback/0/0/0/0/colspan"),
            (FIELD, "/0/fallback/0/0/0/0/rowspan"),
        ],
    )
}
