//! C2-W-117, C2-W-124: where the source joins cells of a row, each lost cell and span has a report, and no cell that reads
//! back has one (carve#8905).
use crate::tree_losses::{FIELD, NODE, check, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const LINK: &str = "[x](a`b)";
const NOTE: &str = r"\`c\` ^\[n]";
const TICK: &str = r"a\`b";

fn cell(content: &Value) -> Value {
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": [content]}]})
}

fn short(value: &str) -> Value {
    cell(&text(value))
}

fn note() -> Value {
    short("`c` ^[n]")
}

fn tick() -> Value {
    short("a`b")
}

fn link_to(href: &str) -> Value {
    cell(&json!({"type": "link", "href": href, "children": [text("x")]}))
}

/// A cell whose backtick opens a code span with the next one of its row.
fn link() -> Value {
    link_to("a`b")
}

fn over(mut cell: Value, field: &str, count: u32) -> Value {
    cell[field] = count.into();
    cell
}

fn mark(span: &str) -> Value {
    json!({"type": "table_cell", "header": false, "span": span, "children": []})
}

fn words(values: &str) -> Vec<Value> {
    values.split(' ').map(short).collect()
}

/// Writes a table of `columns` columns, whose rows are written as the lines of `cells`. The paths of `losses` start at the
/// row, and those with a slash in front at the table.
fn written(
    columns: usize,
    rows: &[Vec<Value>],
    cells: &[&[&str]],
    losses: &[(&str, &str)],
) -> Result<(), Error> {
    let rows: Vec<_> = rows
        .iter()
        .map(|cells| json!({"type": "table_row", "children": cells}))
        .collect();
    let table = json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); columns],
        "children": [{"type": "table_body", "children": rows}],
    });
    let lines = cells
        .iter()
        .map(|cells| format!("| {} |\n", cells.join(" | ")));
    let place = |at: &str| {
        if at.starts_with('/') {
            format!("/0{at}")
        } else {
            format!("/0/0/{at}")
        }
    };
    let losses: Vec<_> = losses.iter().map(|(code, at)| (*code, place(at))).collect();
    let losses: Vec<_> = losses.iter().map(|(code, at)| (*code, &**at)).collect();
    check(&[table], &lines.collect::<String>(), &losses)
}

/// CC-9458 with the mark of the row span in the tree, and CC-9459 with its count alone.
#[test]
fn a_joined_cell_beside_a_row_span_is_the_only_lost_one() -> Result<(), Error> {
    let first = vec![link(), note(), over(tick(), "rowspan", 2)];
    let mut marked = words("p q");
    marked.push(mark("rowspan"));
    let source: [&[&str]; 2] = [&[LINK, NOTE, TICK], &["p", "q", "^"]];
    written(
        3,
        &[first.clone(), marked],
        &source,
        &[(NODE, "0/1"), (FIELD, "1/2/span")],
    )?;
    written(
        3,
        &[first, words("p q")],
        &source,
        &[(NODE, "0/1"), (FIELD, "0/2/rowspan")],
    )
}

/// CC-9465 with the count of the column span alone, and CC-9466 with its mark too.
#[test]
fn a_joined_cell_that_takes_in_a_mark_is_reported_with_it() -> Result<(), Error> {
    let wide = over(link(), "colspan", 2);
    let second = vec![link(), note(), tick(), short("p")];
    let source: [&[&str]; 3] = [
        &[LINK, "<", NOTE, TICK],
        &[LINK, NOTE, TICK, "p"],
        &["p", "q", "p", "q"],
    ];
    written(
        4,
        &[
            vec![wide.clone(), note(), tick()],
            second.clone(),
            words("p q p q"),
        ],
        &source,
        &[(FIELD, "0/0/colspan"), (NODE, "0/1"), (NODE, "1/1")],
    )?;
    written(
        4,
        &[
            vec![wide, mark("colspan"), note(), tick()],
            second,
            words("p q p q"),
        ],
        &source,
        &[(FIELD, "0/1/span"), (NODE, "0/2"), (NODE, "1/1")],
    )
}

/// CC-9467 and CC-9515.
#[test]
fn a_cell_behind_a_joined_one_has_no_report() -> Result<(), Error> {
    let first = vec![
        over(link(), "colspan", 4),
        link(),
        short("w"),
        link(),
        short("w"),
    ];
    written(
        8,
        &[first, words("p q r s t u v w")],
        &[
            &[LINK, "<", "<", "<", LINK, "w", LINK, "w"],
            &["p", "q", "r", "s", "t", "u", "v", "w"],
        ],
        &[(FIELD, "0/0/colspan"), (NODE, "0/0/0"), (NODE, "0/1")],
    )?;
    let mut titled = mark("colspan");
    titled["metadata"] = json!({"title": [text("m")]});
    let mut first = vec![link(), over(short("w"), "colspan", 2), titled, link()];
    first.extend(words("x y z"));
    written(
        7,
        &[first, words("p q r s t u v")],
        &[
            &[LINK, "w", "<", LINK, "x", "y", "z"],
            &["p", "q", "r", "s", "t", "u", "v"],
        ],
        &[
            (NODE, "0/0/0"),
            (NODE, "0/1"),
            (FIELD, "0/1/0/0/value"),
            (FIELD, "0/2/metadata"),
            (NODE, "0/3/0/0"),
        ],
    )
}

/// The trees A and B of the ticket: the second cell takes in the third one.
#[test]
fn the_cell_that_an_earlier_one_takes_in_is_named() -> Result<(), Error> {
    let tick = || link_to("`");
    written(
        3,
        &[vec![note(), tick(), short("`")], words("p q r")],
        &[&[NOTE, "[x](`)", r"\`"], &["p", "q", "r"]],
        &[(NODE, "0/2")],
    )?;
    written(
        4,
        &[
            vec![note(), over(tick(), "colspan", 2), tick()],
            words("p q r s"),
        ],
        &[&[NOTE, "[x](`)", "<", "[x](`)"], &["p", "q", "r", "s"]],
        &[(FIELD, "0/1/colspan"), (NODE, "0/1/0"), (NODE, "0/2")],
    )
}

/// The only row of a table gives it its columns.
#[test]
fn the_lost_column_of_a_joined_row_is_reported() -> Result<(), Error> {
    written(
        3,
        &[vec![link(), note(), tick()]],
        &[&[LINK, NOTE, TICK]],
        &[(FIELD, "/columns"), (NODE, "0/1")],
    )
}

/// A mark that joins nothing reads as a text, and the cell behind it reads back.
#[test]
fn a_mark_that_reads_as_a_text_moves_no_report() -> Result<(), Error> {
    written(
        2,
        &[
            vec![mark("rowspan"), short("w")],
            vec![link(), note()],
            words("p q"),
        ],
        &[&["^", "w"], &[LINK, r"\`c` \^[n]"], &["p", "q"]],
        &[(FIELD, "0/0/span"), (NODE, "1/0/0"), (NODE, "1/1")],
    )
}

/// The source has no pipe for one in a field that it does not hold.
#[test]
fn a_pipe_in_a_lost_field_hides_no_joined_cell() -> Result<(), Error> {
    let with_pipe = |value: &str| {
        let mut text = text(value);
        text["attrs"] = json!({"keyValues": [["key", "|"]]});
        cell(&text)
    };
    written(
        3,
        &[vec![link(), note(), with_pipe("a`b")]],
        &[&[LINK, NOTE, TICK]],
        &[(FIELD, "/columns"), (NODE, "0/1"), (FIELD, "0/2/0/0/attrs")],
    )?;
    written(
        3,
        &[vec![link(), with_pipe("`c` ^[n]"), tick()]],
        &[&[LINK, NOTE, TICK]],
        &[(FIELD, "/columns"), (NODE, "0/1"), (FIELD, "0/1/0/0/attrs")],
    )
}

/// A cell takes in the attributes of the one behind it, whose pipe is one of its text then.
#[test]
fn a_pipe_in_the_attributes_of_a_joined_cell_moves_no_report() -> Result<(), Error> {
    let mut second = short("w`v");
    second["attrs"] = json!({"keyValues": [["k", "|"]]});
    let table = |cells: &[Value]| {
        json!({
            "type": "table",
            "columns": vec![json!({"type": "table_column"}); cells.len()],
            "children": [{"type": "table_body", "children": [{"type": "table_row", "children": cells}]}],
        })
    };
    check(
        &[table(&[link(), second, short("end")])],
        "| [x](a`b) |{k=\"\\|\"} w`v | end |\n",
        &[
            (FIELD, "/0/columns"),
            (NODE, "/0/0/0/0/0"),
            (NODE, "/0/0/0/1"),
            (FIELD, "/0/0/0/1/0/0/value"),
        ],
    )
}

/// The fields of a cell behind a joined one read back with it.
#[test]
fn a_cell_behind_a_joined_one_keeps_its_fields() -> Result<(), Error> {
    let mut named = short("w");
    named["attrs"] = json!({"keyValues": [["k", "v"]]});
    let mut head = short("w");
    head["header"] = true.into();
    let taken = [
        (NODE, "/0/0/0/0/0"),
        (FIELD, "/0/0/0/1"),
        (NODE, "/0/0/0/1/0/0"),
    ];
    let with_head = [
        (NODE, "/0/0/0/0/0"),
        (NODE, "/0/0/0/1"),
        (NODE, "/0/0/0/1/0/0"),
    ];
    for (cell, source, losses) in [(named, "|{k=v} w |", &taken), (head, "|= w |", &with_head)] {
        let table = json!({
            "type": "table",
            "columns": vec![json!({"type": "table_column"}); 4],
            "children": [{"type": "table_body", "children": [
                {"type": "table_row", "children": [link(), link(), cell, short("z")]},
                {"type": "table_row", "children": words("p q r s")},
            ]}],
        });
        check(
            &[table],
            &format!("| {LINK} | {LINK} {source} z |\n| p | q | r | s |\n"),
            losses,
        )?;
    }
    Ok(())
}

/// The mark of another cell gives the last cell a row that the tree does not give it, whatever its content is.
#[test]
fn a_cell_with_the_row_of_another_one_is_reported_as_a_whole() -> Result<(), Error> {
    let mut empty = short("");
    empty["children"][0]["children"] = json!([]);
    let strong = cell(&json!({"type": "strong", "children": [text("b")]}));
    let of_strong = [(NODE, "/0/0/0/1"), (NODE, "/0/0/0/3")];
    let of_empty = [
        (NODE, "/0/0/0/0/0"),
        (FIELD, "/0/0/0/1/rowspan"),
        (FIELD, "/0/0/0/1/0/0/value"),
        (NODE, "/0/0/0/3"),
    ];
    for (last, line, losses) in [
        (strong, r"^\[n] \` k | \`c\` ^\[n] | *b* |", &of_strong[..]),
        (empty, r"\^[n\] ` k | \`c` \^[n] | |", &of_empty),
    ] {
        let first = vec![
            link(),
            over(short("^[n] ` k"), "rowspan", 2),
            over(note(), "rowspan", 2),
            last,
        ];
        let rows =
            [first, words("v w")].map(|cells| json!({"type": "table_row", "children": cells}));
        let table = json!({
            "type": "table",
            "columns": vec![json!({"type": "table_column"}); 4],
            "children": [{"type": "table_body", "children": rows}],
        });
        let source = format!("| {LINK} | {line}\n| v | ^ | ^ | w |\n");
        check(&[table], &source, losses)?;
    }
    Ok(())
}

/// C2-W-145: a count above the limit is lost in any row, so the report of its cell does not stand for it.
#[test]
fn a_joined_cell_keeps_the_report_of_a_count_above_the_limit() -> Result<(), Error> {
    let marks = ["<"; 999];
    let cells = [&[LINK, "w"], &marks[..], &[LINK]].concat();
    written(
        1_003,
        &[vec![link(), over(short("w"), "colspan", 1_001), link()]],
        &[&cells],
        &[
            (FIELD, "/columns"),
            (NODE, "0/0/0"),
            (NODE, "0/1"),
            (FIELD, "0/1/colspan"),
            (NODE, "0/2"),
        ],
    )
}

/// The write compares the cells by their number and reports attributes that the joined cell holds as its text.
#[test]
fn a_pipe_in_attributes_that_the_source_holds_is_counted() -> Result<(), Error> {
    let attrs = json!({"keyValues": [["k", "|"]]});
    let strong = |attrs: Option<&Value>| {
        let mut strong = json!({"type": "strong", "children": [text("s")]});
        if let Some(attrs) = attrs {
            strong["attrs"] = attrs.clone();
        }
        cell(&strong)
    };
    let mut named = short("w");
    named["attrs"] = attrs.clone();
    let inline = [
        link(),
        strong(Some(&attrs)),
        link(),
        strong(None),
        short("end"),
    ];
    let whole = [link(), named, link(), short("w"), short("end")];
    for cells in [inline, whole] {
        let table = json!({
            "type": "table",
            "columns": vec![json!({"type": "table_column"}); 5],
            "children": [{"type": "table_body", "children": [
                {"type": "table_row", "children": cells},
                {"type": "table_row", "children": words("p q r s t")},
            ]}],
        });
        let tree = json!({"type": "document", "astVersion": "3.0", "children": [table]});
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
        let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let paths: Vec<_> = written
            .diagnostics
            .iter()
            .filter_map(|loss| loss.path.as_deref())
            .collect();
        let cell = |at: usize| format!("/children/0/children/0/children/0/children/{at}");
        assert!(paths.contains(&&*cell(1)), "{paths:?}");
        assert!(
            paths
                .iter()
                .all(|path| ![3, 4].iter().any(|at| path.starts_with(&cell(*at)))),
            "{paths:?}"
        );
    }
    Ok(())
}

/// The write names the last cell as a whole, since the row has one cell less. Its content reads back, but not its class.
#[test]
fn a_lost_field_of_the_last_cell_is_reported() -> Result<(), Error> {
    let mut last = short("e");
    last["attrs"] = json!({"classes": ["a b"]});
    let source = r#"{class="a b"} e"#;
    let table = json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); 4],
        "children": [{"type": "table_body", "children": [
            {"type": "table_row", "children": [link(), link(), short("w"), last]},
            {"type": "table_row", "children": words("p q r s")},
        ]}],
    });
    check(
        &[table],
        &format!("| {LINK} | {LINK} | w |{source} |\n| p | q | r | s |\n"),
        &[
            (NODE, "/0/0/0/0/0"),
            (NODE, "/0/0/0/1"),
            (NODE, "/0/0/0/1/0/0"),
            (FIELD, "/0/0/0/3/attrs"),
        ],
    )
}

/// The report of the content alone stood for the lost field too.
#[test]
fn a_lost_field_beside_held_content_is_reported() -> Result<(), Error> {
    let mut strong = cell(&json!({"type": "strong", "children": [text("s")]}));
    strong["attrs"] = json!({"classes": ["a b"]});
    let cells = vec![link(), short("`c`6 ^[n]"), short("w"), strong, link_to("`")];
    let source: [&[&str]; 2] = [
        &[LINK, r"\`c\`6 \^[n]", r#"w |{class="a b"} *s*"#, "[x](`)"],
        &["p", "q", "r", "s", "t"],
    ];
    written(
        5,
        &[cells, words("p q r s t")],
        &source,
        &[(NODE, "0/0/0"), (NODE, "0/1"), (FIELD, "0/3/attrs")],
    )
}

/// The pipe of the code span ends a cell, since its backticks pair with others.
#[test]
fn a_pipe_that_ends_a_cell_hides_no_joined_cell() -> Result<(), Error> {
    let code = || cell(&json!({"type": "code", "value": "c|d"}));
    let mut noted = short("`c`3 ^[n]");
    noted["attrs"] = json!({"keyValues": [["k", "|"]]});
    written(
        4,
        &[vec![link_to("`"), code(), noted, short("e")]],
        &[&["[x](`)", r#"`c|d` |{k="\|"} \`c\`3 ^\[n]"#, "e"]],
        &[
            (FIELD, "/columns"),
            (NODE, "0/0/0"),
            (NODE, "0/1/0/0"),
            (NODE, "0/2"),
        ],
    )?;
    written(
        5,
        &[vec![
            short("n"),
            link_to("`"),
            code(),
            short("`e"),
            short("end"),
        ]],
        &[&["n", "[x](`)", "`c|d`", r"\`e", "end"]],
        &[
            (FIELD, "/columns"),
            (NODE, "0/1/0"),
            (NODE, "0/2"),
            (NODE, "0/2/0/0"),
            (FIELD, "0/3/0/0/value"),
        ],
    )
}

/// An absent field and each written one read back behind a joined cell, whether or not a report named the cell.
#[test]
fn a_field_that_reads_back_behind_a_joined_cell_has_no_report() -> Result<(), Error> {
    let fields = [
        (json!({}), " w"),
        (json!({"align": "left"}), "{<} w"),
        (json!({"align": "right", "valign": "top"}), "{>^} w"),
        (json!({"valign": "middle"}), "{?~} w"),
        (json!({"lang": "de"}), "{:de} w"),
        (
            json!({"attrs": {"id": "i", "classes": ["y", "x"], "keyValues": [["b", "1"], ["a", ""]]}}),
            "{#i .y .x b=1 a} w",
        ),
    ];
    for (fields, source) in fields {
        let mut held = short("w");
        for (name, value) in fields.as_object().into_iter().flatten() {
            held[name] = value.clone();
        }
        for at in [2, 3] {
            let mut cells = vec![link(), link(), short("z")];
            cells.insert(at, held.clone());
            let paths = reported(&cells)?;
            let place = format!("/{at}");
            assert!(
                paths.1.iter().all(|path| !path.starts_with(&place)),
                "{paths:?}"
            );
            assert!(paths.0.contains(&format!("|{source} |")), "{paths:?}");
        }
    }
    Ok(())
}

/// The source and the paths of the losses below the first row, whose cells are `cells`.
fn reported(cells: &[Value]) -> Result<(String, Vec<String>), Error> {
    let row = |cells: &[Value]| json!({"type": "table_row", "children": cells});
    let table = json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); cells.len()],
        "children": [{"type": "table_body", "children": [row(cells), row(&words("p q r s"))]}],
    });
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths = written.diagnostics.iter().filter_map(|loss| {
        let path = loss.path.as_deref()?;
        let path = path.strip_prefix("/children/0/children/0/children/0/children")?;
        Some(path.replace("/children/", "/"))
    });
    let paths = paths.collect();
    Ok((written.source, paths))
}

/// The write compares the cells by their number, so its report of one lost field hid those of the others, and a held field
/// kept its report beside a lost one.
#[test]
fn each_lost_field_behind_a_joined_cell_is_reported_alone() -> Result<(), Error> {
    let mut cell = short("w");
    cell["align"] = "center".into();
    cell["attrs"] = json!({"classes": ["a b"]});
    cell["lang"] = "de".into();
    cell["scope"] = "row".into();
    for at in [2, 3] {
        let mut cells = vec![link(), link(), short("z")];
        cells.insert(at, cell.clone());
        let (_, paths) = reported(&cells)?;
        let place = format!("/{at}");
        let own: Vec<_> = paths
            .iter()
            .filter_map(|path| path.strip_prefix(&place))
            .collect();
        assert_eq!(own, ["/attrs", "/scope"], "{at}");
    }
    Ok(())
}

/// The marks at the start of a row that join nothing read as texts, and the cell behind the joined one reads back.
#[test]
fn marks_in_front_of_a_joined_cell_move_no_report() -> Result<(), Error> {
    for (marks, lost) in [
        (vec!["rowspan"], vec!["/0/span"]),
        (vec!["colspan"], vec!["/0/span"]),
    ] {
        let mut cells: Vec<_> = marks.iter().map(|span| mark(span)).collect();
        cells.extend([link(), link(), short("w")]);
        let (_, paths) = reported(&cells)?;
        let (first, rest): (Vec<_>, Vec<_>) = paths.iter().partition(|path| path.starts_with("/0"));
        assert_eq!(first, lost, "{paths:?}");
        assert!(
            rest.iter().all(|path| !path.starts_with("/3"))
                && rest.iter().any(|path| *path == "/2"),
            "{paths:?}"
        );
    }
    Ok(())
}

/// The first write of the row joined its cells and named the last one as a whole. That report went with the escapes that
/// part the cells, and the lost field had none.
#[test]
fn a_lost_field_in_a_row_that_joins_no_cells_any_more_is_reported() -> Result<(), Error> {
    let mut last = short("w");
    last["scope"] = "row".into();
    written(
        4,
        &[vec![tick(), note(), link(), last], words("p q r s")],
        &[&[TICK, r"\`c\` \^[n]", LINK, "w"], &["p", "q", "r", "s"]],
        &[(FIELD, "0/3/scope")],
    )
}

/// The writer adds the mark of a count to the row, whose cells stand at their places all the same.
#[test]
fn a_mark_that_the_writer_adds_hides_no_lost_field() -> Result<(), Error> {
    let mut last = short("w");
    last["scope"] = "row".into();
    let wide = over(note(), "colspan", 2);
    let second = words("p q r s t");
    let counted = vec![tick(), wide.clone(), link(), last.clone()];
    let marked = vec![tick(), wide, mark("colspan"), link(), last];
    let source: [&[&str]; 2] = [
        &[TICK, r"\`c\` \^[n]", "<", LINK, "w"],
        &["p", "q", "r", "s", "t"],
    ];
    written(
        5,
        &[counted, second.clone()],
        &source,
        &[(FIELD, "0/3/scope")],
    )?;
    written(5, &[marked, second], &source, &[(FIELD, "0/4/scope")])
}

/// The pipes of the last cell split it, so the row has as many cells as the tree, but not at their places.
#[test]
fn a_split_cell_behind_a_joined_one_moves_no_field_report() -> Result<(), Error> {
    let mut named = short("w");
    named["lang"] = "de".into();
    let code = cell(&json!({"type": "code", "value": "c|d|e"}));
    let cells = [link(), link(), short("w"), named, link(), code];
    let (_, paths) = reported(&cells)?;
    assert!(!paths.iter().any(|path| path == "/2/lang"), "{paths:?}");
    Ok(())
}

/// The source has no pipe for one in a lost field, which moves no cell of a row that joins none.
#[test]
fn a_pipe_in_a_lost_field_hides_no_other_one() -> Result<(), Error> {
    let mut last = short("w");
    last["scope"] = "row".into();
    let mut titled = text("a`b");
    titled["metadata"] = json!({"title": [text("a|b")]});
    written(
        4,
        &[vec![cell(&titled), note(), link(), last], words("p q r s")],
        &[&[TICK, r"\`c\` \^[n]", LINK, "w"], &["p", "q", "r", "s"]],
        &[(FIELD, "0/0/0/0/metadata"), (FIELD, "0/3/scope")],
    )
}

/// carve-rs#6450: the content of the second row reads back, so the repair left its lost class without a report. A held
/// field has none.
#[test]
fn a_lost_field_of_a_row_that_keeps_its_content_is_reported() -> Result<(), Error> {
    let mut named = short("u12");
    named["lang"] = "de".into();
    named["attrs"] = json!({"classes": ["x"], "keyValues": [["k", "|"]]});
    named["scope"] = "row".into();
    let mut centered = tick();
    centered["align"] = "center".into();
    let mut header = note();
    header["header"] = true.into();
    header["attrs"] = json!({"keyValues": [["k", "v"]]});
    for (fields, source, lost) in [
        (
            json!({"attrs": {"classes": ["a b"]}}),
            r#"{class="a b"} u14"#,
            &["attrs"][..],
        ),
        (
            json!({"attrs": {"id": "i", "classes": ["a b"]}, "scope": "row", "dir": "rtl"}),
            r#"{#i class="a b"} u14"#,
            &["attrs", "dir", "scope"],
        ),
        (json!({"attrs": {"id": "a b"}}), r#"{id="a b"} u14"#, &[]),
        (
            json!({"attrs": {"keyValues": [["k", "a b"]]}}),
            r#"{k="a b"} u14"#,
            &[],
        ),
        (
            json!({"lang": "de", "align": "right", "valign": "top"}),
            "{>^ :de} u14",
            &[],
        ),
        // The report of a value inside the attributes stands for no other loss there.
        (
            json!({"attrs": {"classes": ["a b"], "keyValues": [["k", "a\nb"]]}}),
            r#"{class="a b" k="a b"} u14"#,
            &["attrs/keyValues/0/1", "attrs"],
        ),
        (
            json!({"attrs": {"classes": ["x"], "keyValues": [["k", "a\nb"]]}}),
            r#"{.x k="a b"} u14"#,
            &["attrs/keyValues/0/1"],
        ),
    ] {
        let mut cell = short("u14");
        for (name, value) in fields.as_object().into_iter().flatten() {
            cell[name] = value.clone();
        }
        let first = vec![
            note(),
            short("u01"),
            short("u02"),
            link(),
            short("u04"),
            link(),
        ];
        let second = vec![
            short("u10"),
            tick(),
            named.clone(),
            centered.clone(),
            cell,
            header.clone(),
        ];
        let table = json!({
            "type": "table",
            "columns": vec![json!({"type": "table_column"}); 6],
            "children": [{"type": "table_body", "children": [
                {"type": "table_row", "children": first},
                {"type": "table_row", "children": second},
            ]}],
        });
        let source = format!(
            "| {NOTE} | u01 | u02 | {LINK} | u04 | {LINK} |\n\
             | u10 | {TICK} |{{.x :de k=\"\\|\"}} u12 |{{~}} {TICK} |{source} |={{k=v}} \\`c` \\^[n] |\n"
        );
        let paths: Vec<_> = lost
            .iter()
            .map(|field| format!("/0/0/1/4/{field}"))
            .collect();
        let mut losses = vec![
            (NODE, "/0/0/0/3/0"),
            (NODE, "/0/0/0/4"),
            (NODE, "/0/0/0/5"),
            (FIELD, "/0/0/1/2/scope"),
        ];
        losses.extend(paths.iter().map(|path| (FIELD, &**path)));
        check(&[table], &source, &losses)?;
    }
    Ok(())
}

/// Every source of this table loses the scope, so its report is no reason to choose another one.
#[test]
fn a_lost_field_of_a_row_that_keeps_its_content_changes_no_source() -> Result<(), Error> {
    let mut scoped = short("`c`3 ^[n]");
    scoped["scope"] = "row".into();
    let mut head = short("a*b*");
    head["header"] = true.into();
    head["attrs"] = json!({"id": "i`j", "classes": ["x", "y"]});
    let table = json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); 2],
        "children": [{"type": "table_body", "children": [
            {"type": "table_row", "children": [head, tick()]},
            {"type": "table_row", "children": [short("u5"), scoped]},
        ]}],
    });
    check(
        &[table],
        "|={id=\"i`j\" .x .y} a*b* | a`b |\n| u5 | \\`c`3 ^\\[n] |\n",
        &[
            (NODE, "/0/0"),
            (NODE, "/0/0/0/1"),
            (FIELD, "/0/0/1/1/scope"),
        ],
    )
}

/// The first write of the language reads as one with an attribute, which the cell does not have.
#[test]
fn a_lost_language_loses_no_attributes_of_a_cell_without_any() -> Result<(), Error> {
    let mut named = short("u");
    named["lang"] = "d e".into();
    let table = json!({
        "type": "table",
        "columns": vec![json!({"type": "table_column"}); 2],
        "children": [{"type": "table_body", "children": [
            {"type": "table_row", "children": [named, short("w")]},
        ]}],
    });
    check(
        &[table],
        "|\\{:d e} u | w |\n",
        &[(FIELD, "/0/0/0/0"), (FIELD, "/0/0/0/0/lang")],
    )
}
