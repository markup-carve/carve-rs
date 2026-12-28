//! C2-W-088, C2-W-117: a loss in one row of a pipe table changes no escape of a row that a row span starts in or reaches
//! into (carve#8863).
use crate::tree_losses::{FIELD, NODE, check, text};
use carve::api::Error;
use serde_json::{Value, json};

fn cell(content: &Value) -> Value {
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": [content]}]})
}

fn note() -> Value {
    cell(&text("`c` ^[n]"))
}

/// A cell that no source can spell.
fn lost() -> Value {
    cell(&json!({"type": "link", "href": "a`b", "children": [text("x")]}))
}

fn over(mut cell: Value, field: &str, count: u32) -> Value {
    cell[field] = count.into();
    cell
}

fn mark(span: &str) -> Value {
    json!({"type": "table_cell", "header": false, "span": span, "children": []})
}

fn table(columns: usize, bodies: &[&[&[Value]]]) -> Value {
    let row = |cells: &&[Value]| json!({"type": "table_row", "children": cells});
    let body = |rows: &&[&[Value]]| json!({"type": "table_body", "children": rows.iter().map(row).collect::<Vec<_>>()});
    json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); columns],
        "children": bodies.iter().map(body).collect::<Vec<_>>(),
    })
}

/// The sources of `note()`: with each escape, and with those that a row with one other backtick needs.
const FULL: &str = r"\`c\` ^\[n]";
const FIRST: &str = r"\`c` ^\[n]";
/// Behind a cell that no source can spell.
const TAKEN: &str = r"\`c` \^[n]";
const LOST: &str = "[x](a`b)";

/// `rows` are written as the lines of `cells`. Each loss is a code with its path below the body.
fn written(
    columns: usize,
    rows: &[&[Value]],
    cells: &[&[&str]],
    losses: &[(&str, &str)],
) -> Result<(), Error> {
    let lines = cells
        .iter()
        .map(|cells| format!("| {} |\n", cells.join(" | ")));
    let losses: Vec<_> = losses
        .iter()
        .map(|(code, at)| (*code, format!("/0/0{at}")))
        .collect();
    let losses: Vec<_> = losses.iter().map(|(code, at)| (*code, &**at)).collect();
    check(
        &[table(columns, &[rows])],
        &lines.collect::<String>(),
        &losses,
    )
}

/// CC-9362, with the marks of the span in the tree and with its count alone.
#[test]
fn a_loss_in_another_row_keeps_the_escapes_of_a_row_with_a_row_span() -> Result<(), Error> {
    let first = [over(note(), "rowspan", 2), note()];
    let marked = [mark("rowspan"), note()];
    for second in [&marked[..], &marked[1..]] {
        written(
            2,
            &[&first, second, &[note(), note()], &[lost(), note()]],
            &[&[FULL, FULL], &["^", FIRST], &[FULL, FULL], &[LOST, TAKEN]],
            &[(NODE, "/3/0/0"), (NODE, "/3/1")],
        )?;
    }
    Ok(())
}

/// The row that the span reaches into has the loss, or more than one text to escape.
#[test]
fn a_row_below_a_row_span_takes_its_own_escapes() -> Result<(), Error> {
    let first = [over(note(), "rowspan", 2), note(), note()];
    written(
        3,
        &[&first, &[lost(), note()], &[note(), note(), note()]],
        &[&[FULL; 3], &["^", LOST, TAKEN], &[FULL; 3]],
        &[(NODE, "/1/0/0"), (NODE, "/1/1")],
    )?;
    let middle = [note(), over(note(), "rowspan", 2), note()];
    written(
        3,
        &[&middle, &[note(), note()], &[lost(), note()]],
        &[&[FULL; 3], &[FULL, "^", FULL], &[LOST, TAKEN]],
        &[(NODE, "/2/0/0"), (NODE, "/2/1")],
    )
}

/// carve#8864: the repair writes no `^` for a row span that a wider cell has ended.
#[test]
fn a_row_span_below_a_wider_cell_adds_no_mark_to_a_repaired_row() -> Result<(), Error> {
    let first = [note(), over(note(), "rowspan", 2)];
    let wide = [over(note(), "colspan", 2)];
    written(
        3,
        &[&first, &wide, &[note(), note()], &[lost(), note(), note()]],
        &[
            &[FULL, FULL],
            &[FIRST, "<"],
            &[FULL, FULL],
            &[LOST, r"\`c\` \^[n]", TAKEN],
        ],
        &[
            (FIELD, "/0/1/span"),
            (NODE, "/3/0/0"),
            (FIELD, "/3/2/0/0/value"),
        ],
    )
}

/// The marks below a cell of two columns join nothing, so their row stays as it is, and the other rows are written again.
#[test]
fn a_mark_that_joins_nothing_keeps_the_other_rows() -> Result<(), Error> {
    let short = || cell(&text("q"));
    let wide = over(over(short(), "colspan", 2), "rowspan", 2);
    written(
        3,
        &[
            &[note(), note(), note()],
            &[short(), wide, mark("colspan")],
            &[note(), mark("rowspan"), mark("colspan")],
            &[lost(), note(), short()],
        ],
        &[
            &[FULL; 3],
            &["q", "q", "<"],
            &[FIRST, "^", "<"],
            &[LOST, r"\`c` ^[n]", "q"],
        ],
        &[
            (FIELD, "/2/1/span"),
            (NODE, "/3/0/0"),
            (FIELD, "/3/1/0/0/value"),
            (NODE, "/3/2"),
        ],
    )
}

/// A mark behind one that is taken out keeps the column of its cell.
#[test]
fn a_mark_stands_below_its_own_cell() -> Result<(), Error> {
    let [q, x, u, y] = ["q", "x", "u", "y"].map(|value| cell(&text(value)));
    let first = [q.clone(), over(q.clone(), "rowspan", 2), q.clone(), q];
    let second = [
        over(x.clone(), "colspan", 2),
        u.clone(),
        over(y.clone(), "rowspan", 2),
    ];
    written(
        4,
        &[&first, &second, &[x, u, y]],
        &[&["q"; 4], &["x", "<", "u", "y"], &["x", "u", "y", "^"]],
        &[(FIELD, "/0/1/span")],
    )
}

/// The first row takes in the cell with the span, so the next one has no mark, and the count is reported.
#[test]
fn a_mark_of_a_cell_that_a_loss_takes_in_is_reported() -> Result<(), Error> {
    let short = || cell(&text("q"));
    written(
        3,
        &[
            &[lost(), over(note(), "rowspan", 2), short()],
            &[note(), note()],
        ],
        &[&[LOST, r"\`c` ^[n]", "q"], &[FULL, FULL]],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/rowspan"),
            (FIELD, "/0/1/0/0/value"),
            (NODE, "/0/2"),
        ],
    )?;
    let twice = [lost(), note(), lost(), over(note(), "rowspan", 2)];
    written(
        4,
        &[&twice, &[note(), note(), note()]],
        &[&[LOST, r"\`c\` ^[n]", LOST, r"\`c` ^[n]"], &[FULL; 3]],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/0/0/value"),
            (NODE, "/0/2"),
            (FIELD, "/0/3/span"),
            (FIELD, "/0/3/0/0/value"),
        ],
    )
}

/// A mark in the first row of a group joins no cell of the group above.
#[test]
fn a_mark_joins_no_cell_of_another_group() -> Result<(), Error> {
    let first = [mark("rowspan"), note()];
    let bodies: [&[&[Value]]; 2] = [
        &[&[note(), note()]],
        &[&first, &[note(), note()], &[lost(), note()]],
    ];
    let rows = [[FULL, FULL], ["^", FIRST], [FULL, FULL], [LOST, TAKEN]];
    let rows = rows.map(|cells| format!("| {} |\n", cells.join(" | ")));
    check(
        &[table(2, &bodies)],
        &format!("{{body-rows=1,3}}\n{}", rows.concat()),
        &[
            (FIELD, "/0/1/0/0/span"),
            (FIELD, "/0/1/0/1/0/0/value"),
            (NODE, "/0/1/2/0/0"),
            (NODE, "/0/1/2/1"),
        ],
    )
}

/// Row 1 has no place for the mark of a cell that row 0 moves, so the marks of the row below it, which keeps its cells,
/// move too.
#[test]
fn the_marks_below_a_moved_mark_move_with_it() -> Result<(), Error> {
    let short = |value: &str| cell(&text(value));
    let first = [lost(), note(), over(short("r"), "rowspan", 3)];
    let second = [note(), over(note(), "rowspan", 2)];
    written(
        3,
        &[&first, &second, &[short("a")]],
        &[&[LOST, r"\`c` ^[n]", "r"], &[FULL, FULL], &["a", "^"]],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/0/0/value"),
            (NODE, "/0/2"),
            (FIELD, "/0/2/span"),
        ],
    )
}

/// The first row has only a header cell left, so it is a head, and no mark of the body joins it.
#[test]
fn a_mark_joins_no_first_row_that_reads_as_a_head() -> Result<(), Error> {
    let mut first = over(lost(), "rowspan", 2);
    first["header"] = true.into();
    let rows: &[&[Value]] = &[&[first, note()], &[note()], &[note(), note()]];
    check(
        &[table(2, &[rows])],
        &format!("|= {LOST} | {TAKEN} |\n| {FULL} |\n| {FULL} | {FULL} |\n"),
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/0/0/rowspan"),
            (NODE, "/0/0/0/0/0"),
            (FIELD, "/0/0/0/1/0/0/value"),
        ],
    )
}

/// The loss takes in the cell in front of a mark, so the mark stands below another cell, and it is reported although the
/// cell that it belongs to keeps its content: as the count of that cell, or as the mark of the tree.
#[test]
fn a_shorter_row_span_is_reported() -> Result<(), Error> {
    let first = [note(), note(), over(note(), "rowspan", 3)];
    let short = |value: &str| cell(&text(value));
    let second = [short("u"), short("v"), mark("rowspan")];
    let third = [lost(), note(), mark("rowspan")];
    for (count, report) in [(2, (FIELD, "/0/2/rowspan")), (3, (NODE, "/2/2"))] {
        let mut losses = vec![(NODE, "/2/0/0"), (FIELD, "/2/1"), (NODE, "/2/1/0"), report];
        losses.sort_by_key(|(_, path)| *path);
        written(
            3,
            &[&first, &second[..count], &third[..count]],
            &[&[FULL; 3], &["u", "v", "^"], &[LOST, TAKEN, "^"]],
            &losses,
        )?;
    }
    Ok(())
}

/// The first write loses the row span in the middle, and the repaired source holds it.
#[test]
fn a_row_span_that_the_repair_gives_back_has_no_report() -> Result<(), Error> {
    let short = |value: &str| cell(&text(value));
    let first = [note(), over(short("a"), "rowspan", 2), note()];
    written(
        3,
        &[&first, &[note(), note()], &[lost(), note(), short("b")]],
        &[
            &[FULL, "a", FULL],
            &[FULL, "^", FULL],
            &[LOST, r"\`c` ^[n]", "b"],
        ],
        &[(NODE, "/2/0/0"), (FIELD, "/2/1/0/0/value"), (NODE, "/2/2")],
    )
}

/// Equal cells beside a mark that reads as a text, and beside a joined cell, keep their own marks.
#[test]
fn equal_cells_keep_their_own_marks() -> Result<(), Error> {
    let [q, caret] = ["q", "^"].map(|value| cell(&text(value)));
    let wide = over(caret.clone(), "colspan", 2);
    written(
        4,
        &[
            &[mark("rowspan"), caret, wide],
            &[lost(), note(), q.clone(), q],
        ],
        &[&["^", r"\^", r"\^", "<"], &[LOST, r"\`c` ^[n]", "q", "q"]],
        &[
            (FIELD, "/0/0/span"),
            (NODE, "/1/0/0"),
            (FIELD, "/1/1/0/0/value"),
            (NODE, "/1/3"),
        ],
    )?;
    // The marks of the last cell stand below no cell, since the row has one cell less.
    written(
        4,
        &[
            &[lost(), note(), note(), over(note(), "rowspan", 2)],
            &[note(), note(), note()],
        ],
        &[&[LOST, FULL, FULL, FULL], &[FULL, FULL, FULL, "^"]],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/3/rowspan"),
            (FIELD, "/0/3/0/0/value"),
        ],
    )
}

/// Table 3037 of the random run: the last cell of the first row has its count, but by the mark of the cell that the link
/// takes in. Its own mark reads as a text, so both marks are reported.
#[test]
fn a_mark_of_another_cell_holds_no_row_span() -> Result<(), Error> {
    let short = |value: &str| cell(&text(value));
    let over = |value: &str| over(short(value), "rowspan", 2);
    written(
        4,
        &[
            &[lost(), over("a"), short("^[n] `"), over("b")],
            &[short("v"), mark("rowspan"), short("w"), mark("rowspan")],
        ],
        &[&[LOST, "a", r"\^[n] `", "b"], &["v", "^", "w", "^"]],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/0/0/value"),
            (NODE, "/0/2"),
            (FIELD, "/0/3/0/0/value"),
            (FIELD, "/1/1/span"),
            (FIELD, "/1/3/span"),
        ],
    )
}

/// The link takes in the cell behind it, whose mark then gives the next cell its count. That cell loses only its text.
#[test]
fn a_count_that_reads_back_beside_a_joined_cell_has_no_report() -> Result<(), Error> {
    let short = |value: &str| cell(&text(value));
    let over = |cell: Value| over(cell, "rowspan", 2);
    written(
        4,
        &[
            &[lost(), over(short("^[n] ` k")), over(note()), short("b")],
            &[short("v"), short("w")],
        ],
        &[
            &[LOST, r"\^[n\] ` k", r"\`c` ^[n]", "b"],
            &["v", "^", "^", "w"],
        ],
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/rowspan"),
            (FIELD, "/0/1/0/0/value"),
            (FIELD, "/0/2/0/0/value"),
            (NODE, "/0/3"),
        ],
    )
}

/// The second cell takes in the third one, so the count that stands there is not that of the third one.
#[test]
fn a_count_of_the_cell_that_takes_in_another_is_not_its_own() -> Result<(), Error> {
    let over = |cell: Value| over(cell, "rowspan", 2);
    let short = |value: &str| cell(&text(value));
    let link = json!({"type": "link", "href": "a\nb", "children": [text("x")]});
    written(
        4,
        &[
            &[cell(&link), over(lost()), over(note()), short("b")],
            &[short("v"), short("w")],
        ],
        &[
            &["[x](a b)", LOST, r"\`c` ^[n]", "b"],
            &["v", "^", "^", "w"],
        ],
        &[
            (NODE, "/0/0/0/0"),
            (FIELD, "/0/1/rowspan"),
            (NODE, "/0/1/0"),
            (FIELD, "/0/2/rowspan"),
            (FIELD, "/0/2/0/0/value"),
            (NODE, "/0/3"),
        ],
    )
}
