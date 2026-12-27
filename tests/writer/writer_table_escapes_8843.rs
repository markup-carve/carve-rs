//! C2-W-088, C2-W-117: a loss in one cell of a pipe table hides neither a missing escape nor a lost cell in another one
//! (carve#8843, carve#8844).
use crate::tree_losses::{FIELD, NODE, block, check, comment, hard, row, soft, text};
use carve::api::{
    Carve, Error, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions, decode_tree,
    parse_with_layout,
};
use serde_json::{Value, json};

/// The source of `note()` between two pipes.
const NOTE: &str = r"\`c\` ^\[n]";

fn note() -> Value {
    text("`c` ^[n]")
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn link() -> Value {
    json!({"type": "link", "href": "a`b", "children": [text("x")]})
}

/// `cells` in one row are written as `source`. Each loss is a code with its path below the row.
fn written(cells: &[Value], source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let paths: Vec<_> = losses
        .iter()
        .map(|(code, at)| (*code, format!("/0/0/0/{at}")))
        .collect();
    let losses: Vec<_> = paths
        .iter()
        .map(|(code, at)| (*code, at.as_str()))
        .collect();
    check(&[row(cells)], source, &losses)
}

#[test]
fn a_break_at_the_edge_of_a_cell_keeps_the_escapes_of_its_cell() -> Result<(), Error> {
    let superscript = block("superscript", &json!([text("a_b_"), code("v")]));
    written(
        &[json!([note(), soft()]), json!([superscript])],
        &format!("| {NOTE} | {{^a_b_`v`^}} |\n"),
        &[(NODE, "0/0/1")],
    )?;
    let starts = json!([soft(), note()]);
    let both = json!([soft(), text(" "), soft(), note(), text(" "), soft()]);
    let behind = json!([note(), hard(), soft()]);
    let (first, second, last) = ((NODE, "0/0/0"), (NODE, "0/0/2"), (NODE, "0/0/5"));
    for (cell, source, losses) in [
        (starts, NOTE.to_string(), vec![first]),
        (both, NOTE.to_string(), vec![first, second, last]),
        (behind, format!("{NOTE}\\ "), vec![second]),
    ] {
        let source = format!("| {source} | `v` |\n");
        written(&[cell, json!([code("v")])], &source, &losses)?;
    }
    Ok(())
}

#[test]
fn a_loss_in_another_cell_keeps_the_escapes() -> Result<(), Error> {
    let named = json!({"type": "text", "value": "x", "attrs": {"id": "b"}});
    let both_values = vec![(FIELD, "2/0/1/value"), (FIELD, "2/0/2/value")];
    for (cell, source, losses) in [
        (json!([text("a\nb")]), "a b", vec![(FIELD, "2/0/0/value")]),
        (json!([code("a\nb")]), "`a b`", vec![(FIELD, "2/0/0/value")]),
        (json!([named]), "x", vec![(FIELD, "2/0/0/attrs")]),
        (
            json!([text("x"), comment("line", "q"), text("y")]),
            "x %% qy",
            both_values.clone(),
        ),
        (
            json!([text("x"), comment("braced", "q %} r"), text("y")]),
            "x{% q %} r %}y",
            both_values,
        ),
        (json!([code("a"), code("b")]), "`ab`", vec![(NODE, "2/0/1")]),
    ] {
        let source = format!("| {NOTE} | `v` | {source} |\n");
        written(
            &[json!([note()]), json!([code("v")]), cell],
            &source,
            &losses,
        )?;
    }
    Ok(())
}

#[test]
fn a_row_that_loses_two_cells_reports_both_and_keeps_the_row_above() -> Result<(), Error> {
    let mut table = row(&[json!([note()]), json!([code("v")])]);
    let lossy = row(&[json!([link()]), json!([code("x|y")])]);
    let rows = "/children/0/children";
    let below = lossy.pointer(rows).and_then(|rows| rows.get(0)).cloned();
    if let Some(rows) = table.pointer_mut(rows).and_then(Value::as_array_mut) {
        rows.extend(below);
    }
    check(
        &[table],
        &format!("| {NOTE} | `v` |\n| [x](a`b) | `x|y` |\n"),
        &[(NODE, "/0/0/1/0/0"), (NODE, "/0/0/1/1/0/0")],
    )
}

/// A row whose last cell holds `block`.
fn row_with_block(cells: &[Value], block: &Value) -> Value {
    let mut table = row(cells);
    let place = format!(
        "/children/0/children/0/children/{}/children",
        cells.len() - 1
    );
    if let Some(blocks) = table.pointer_mut(&place) {
        *blocks = json!([block]);
    }
    table
}

#[test]
fn a_block_in_a_cell_beside_a_loss_keeps_its_text_and_its_report() -> Result<(), Error> {
    let (edge, empty) = (json!([note(), soft()]), json!([]));
    for (content, source, losses) in [
        (
            block("paragraph", &json!([text("hello")])),
            "hello",
            vec![(NODE, "/0/0/0/0/0/1"), (NODE, "/0/0/0/2")],
        ),
        (
            json!({"type": "code_block", "value": "a b"}),
            "a b",
            vec![(NODE, "/0/0/0/0/0/1"), (NODE, "/0/0/0/2")],
        ),
    ] {
        let table = row_with_block(&[edge.clone(), json!([code("v")]), empty.clone()], &content);
        check(&[table], &format!("| {NOTE} | `v` | {source} |\n"), &losses)?;
    }
    Ok(())
}

/// carve-php#7918: a repaired row takes back no report of what stands beside the rows.
#[test]
fn a_loss_beside_the_rows_of_a_table_stays_reported() -> Result<(), Error> {
    let table = |change: &dyn Fn(&mut Value)| {
        let mut table = row(&[json!([text("`x`")]), json!([text("`")])]);
        change(&mut table);
        table
    };
    let caption = |children: Value| {
        table(&|table| {
            table["caption"] = block("caption", &json!([block("paragraph", &children)]));
        })
    };
    let line = "| \\`x\\` | ` |\n";
    for (table, source, loss) in [
        (
            table(&|table| table["caption"] = block("caption", &json!([]))),
            line.to_string(),
            (NODE, "/0/caption"),
        ),
        (
            caption(json!([code("a"), code("b")])),
            format!("{line}^ `ab`\n"),
            (NODE, "/0/caption/0/1"),
        ),
        (
            caption(json!([text("a\nb")])),
            format!("{line}^ a\n  b\n"),
            (FIELD, "/0/caption/0/0/value"),
        ),
        (
            table(&|table| {
                let groups = table.pointer_mut("/children").and_then(Value::as_array_mut);
                if let Some(groups) = groups {
                    groups.push(block("table_foot", &json!([])));
                }
            }),
            line.to_string(),
            (NODE, "/0/1"),
        ),
        (
            table(&|table| {
                table["children"][0]["children"][0]["children"][0]["scope"] = "row".into();
            }),
            line.to_string(),
            (FIELD, "/0/0/0/0/scope"),
        ),
    ] {
        check(&[table], &source, &[loss])?;
    }
    Ok(())
}

/// carve-php#7918: a line comment in the table takes the line above it, and the row below it keeps its escapes.
#[test]
fn a_line_comment_in_a_table_keeps_its_report_beside_the_rows() -> Result<(), Error> {
    let mut table = row(&[json!([text("`x`")]), json!([text("`")])]);
    if let Some(groups) = table.pointer_mut("/children").and_then(Value::as_array_mut) {
        groups.insert(0, comment("line", "q"));
    }
    check(
        &[table],
        "%% q\n| \\`x\\` | ` |\n",
        &[(NODE, "/0"), (FIELD, "/0/0/value")],
    )
}

/// A span with counts has no cell for its marks, so the cells behind it stand further right in the source.
#[test]
fn the_cells_beside_a_span_keep_their_escapes() -> Result<(), Error> {
    let texts = ["b", "c", "d", "e"].map(|value| json!([text(value)]));
    let mut table = row(&texts);
    let mut wide = row(&[
        json!([text("a")]),
        json!([note(), soft()]),
        json!([code("v")]),
    ]);
    let first = "/children/0/children/0";
    if let Some(cell) = wide.pointer_mut(&format!("{first}/children/0")) {
        cell["colspan"] = 2.into();
    }
    let wide = wide.pointer(first).cloned();
    let rows = table.pointer_mut("/children/0/children");
    if let Some(rows) = rows.and_then(Value::as_array_mut) {
        rows.splice(0..0, wide);
    }
    check(
        &[table],
        &format!("| a | < | {NOTE} | `v` |\n| b | c | d | e |\n"),
        &[(NODE, "/0/0/0/1/0/1")],
    )
}

/// A cell that reaches into another row: its table is written as a whole.
#[test]
fn the_marks_of_a_rowspan_stay_beside_a_repaired_row() -> Result<(), Error> {
    let texts = ["a", "b", "r"].map(|value| json!([text(value)]));
    let mut table = row(&texts);
    if let Some(cell) = table.pointer_mut("/children/0/children/0/children/2") {
        cell["rowspan"] = 2.into();
    }
    let below = row(&[json!([note(), soft()]), json!([code("v")])]);
    let below = below.pointer("/children/0/children/0").cloned();
    let rows = table.pointer_mut("/children/0/children");
    if let Some(rows) = rows.and_then(Value::as_array_mut) {
        rows.extend(below);
    }
    check(
        &[table],
        &format!("| a | b | r |\n| {NOTE} | `v` | ^ |\n"),
        &[(NODE, "/0/0/1/0/0/1")],
    )
}

/// The rows are written beside the definitions of the document, so a text that spells a reference keeps its escapes.
#[test]
fn a_text_that_spells_a_reference_keeps_its_escapes_in_a_lossy_row() -> Result<(), Error> {
    let cells = [
        json!([note(), soft()]),
        json!([code("v")]),
        json!([text("[n][]")]),
    ];
    let definition =
        json!({"type": "link_reference_definition", "href": "/n", "key": "n", "namespace": "link"});
    check(
        &[row(&cells), definition],
        &format!("| {NOTE} | `v` | \\[n]\\[] |\n\n[n]: /n\n"),
        &[(NODE, "/0/0/0/0/0/1")],
    )
}

/// A repaired row still lacks a blank at the edge of its cell, so that report stays.
#[test]
fn a_lost_blank_in_a_repaired_row_stays_reported() -> Result<(), Error> {
    written(
        &[
            json!([text("`q`"), soft()]),
            json!([text(" b "), code("v")]),
        ],
        "| \\`q\\` | b `v` |\n",
        &[(NODE, "0/0/1"), (FIELD, "1/0/0/value")],
    )
}

/// A row that no form spells takes the escapes before its losses are named.
#[test]
fn an_escaped_text_beside_an_unspellable_link_is_not_reported() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "a`b", "children": [text("`x`")]});
    written(
        &[json!([link, text(" *s*")]), json!([text("`q`"), soft()])],
        "| [\\`x`](a`b) \\*s* | \\`q`  |\n",
        &[(NODE, "0/0"), (NODE, "1/0/1")],
    )
}

#[test]
fn a_span_that_is_lost_as_a_whole_has_one_report() -> Result<(), Error> {
    let small = block("small_caps", &json!([text("^[n] ")]));
    written(
        &[
            json!([code("a|b"), text("{.k}")]),
            json!([code("a\nb"), code("a\nb"), text("<http://e.x>")]),
            json!([small, text("x\n`y`"), text("{.k}")]),
        ],
        "| `a|b`\\{.k} | `a ba b`\\<http://e.x> | ^\\[n] x \\`y`{.k} |\n",
        &[(NODE, "1/0/1"), (NODE, "2/0/0"), (FIELD, "2/0/1/value")],
    )
}

#[test]
fn the_rows_of_a_note_keep_their_escapes() -> Result<(), Error> {
    let mut table = row(&[json!([text("a")]), json!([text("b")])]);
    let lossy = row(&[json!([note()]), json!([code("v"), soft()])]);
    let rows = "/children/0/children";
    let below = lossy.pointer(rows).and_then(|rows| rows.get(0)).cloned();
    if let Some(rows) = table.pointer_mut(rows).and_then(Value::as_array_mut) {
        rows.extend(below);
    }
    let footnote =
        json!({"type": "footnote", "namespace": "footnote", "key": "n", "children": [table]});
    check(
        &[footnote],
        &format!("[^n]: | a | b |\n  | {NOTE} | `v` |\n"),
        &[(NODE, "/0/0/0/1/1/0/1")],
    )
}

#[test]
fn a_break_at_the_edge_of_an_emphasis_in_a_wrapper_keeps_its_text() -> Result<(), Error> {
    let emphasis = block("emphasis", &json!([hard(), text("x")]));
    let kbd = json!({"type": "inline_extension", "name": "kbd", "children": [emphasis]});
    written(
        &[json!([kbd])],
        "| :kbd[{/\\ x/}] |\n",
        &[(NODE, "0/0/0/0/0")],
    )
}

#[test]
fn a_table_without_a_loss_stays() -> Result<(), Error> {
    let source = format!("| {NOTE} | `v` |\n| a\\ | b |\n+ c | |\n");
    assert_eq!(
        Carve::new().format(&source, &FormatOptions::default())?,
        source
    );
    Ok(())
}

/// carve-js#6948: a node whose field is lost still stands in the source, so it is not lost as a whole.
#[test]
fn a_lost_field_is_the_only_report_of_its_node() -> Result<(), Error> {
    let mention = lost_mention();
    let image = json!({"type": "image", "src": "u", "alt": "a\nb"});
    let strong = block("strong", &json!([text("s "), mention]));
    let quote = json!([text("`x`"), soft()]);
    for (node, source, loss) in [
        (mention.clone(), "@me", "0/0/0/attrs"),
        (image, "![a b](u)", "0/0/0/alt"),
        (strong, "*s @me*", "0/0/0/1/attrs"),
    ] {
        written(
            &[json!([node])],
            &format!("| {source} |\n"),
            &[(FIELD, loss)],
        )?;
        written(
            &[json!([node]), quote.clone(), json!([text("`")])],
            &format!("| {source} | \\`x\\` | ` |\n"),
            &[(FIELD, loss), (NODE, "1/0/1")],
        )?;
    }
    Ok(())
}

/// carve-js#6948: the comment and the group that no source holds as they are keep a report beside a repaired row.
#[test]
fn a_changed_comment_and_an_empty_group_stay_reported() -> Result<(), Error> {
    for (group, below, loss) in [
        (comment("line", "a "), "%% a\n", (FIELD, "/0/1/value")),
        (block("table_foot", &json!([])), "", (NODE, "/0/1")),
    ] {
        for (cells, source) in [
            (["`x`", "`"], "| \\`x\\` | ` |\n"),
            (["`", "`x`"], "| \\` | \\`x` |\n"),
        ] {
            let mut table = row(&cells.map(|value| json!([text(value)])));
            if let Some(groups) = table.pointer_mut("/children").and_then(Value::as_array_mut) {
                groups.push(group.clone());
            }
            check(&[table], &format!("{source}{below}"), &[loss])?;
        }
    }
    Ok(())
}

/// carve-js#6948: a mark beside the count of its cell keeps no row from its escapes.
#[test]
fn a_text_beside_a_rowspan_with_its_mark_keeps_its_escapes() -> Result<(), Error> {
    let mut table = row(&[json!([text("`x`")]), json!([text("`")])]);
    if let Some(cell) = table.pointer_mut("/children/0/children/0/children/1") {
        cell["rowspan"] = 2.into();
    }
    let mark = json!({"type": "table_cell", "header": false, "span": "rowspan", "children": []});
    let mut below = row(&[json!([code("a"), code("b")])]);
    let below = below.pointer_mut("/children/0/children/0").map(|below| {
        if let Some(cells) = below["children"].as_array_mut() {
            cells.push(mark);
        }
        below.clone()
    });
    let rows = table.pointer_mut("/children/0/children");
    if let Some(rows) = rows.and_then(Value::as_array_mut) {
        rows.extend(below);
    }
    check(
        &[table],
        "| \\`x\\` | ` |\n| `ab` | ^ |\n",
        &[(NODE, "/0/0/1/0/0/1")],
    )
}

fn lost_mention() -> Value {
    json!({"type": "mention", "kind": "user", "target": "me", "attrs": {"id": "z"}})
}

/// The report of a field below a node does not hide that the node itself loses its class.
#[test]
fn a_wrapper_around_a_lost_field_reports_its_own_loss() -> Result<(), Error> {
    let mut strong = block("strong", &json!([text("a*"), lost_mention()]));
    strong["attrs"] = json!({"classes": ["c"]});
    check(
        &[row(&[json!([strong, link()]), json!([code("v")])])],
        "| *a*@me*{.c}[x](a`b) | `v` |\n",
        &[
            (FIELD, "/0/columns"),
            (FIELD, "/0/0/0/0/0/0/attrs"),
            (FIELD, "/0/0/0/0/0/0/0/value"),
            (NODE, "/0/0/0/0/0/0/1"),
            (FIELD, "/0/0/0/0/0/0/1/attrs"),
            (NODE, "/0/0/0/1"),
        ],
    )
}

/// The writer spells the line feed as a space, so the rest of the row keeps its marks.
#[test]
fn a_line_feed_in_an_alt_text_keeps_the_marks_around_it() -> Result<(), Error> {
    let image = json!({"type": "image", "src": "u", "alt": "a\nb"});
    let strong = block("strong", &json!([text("a*"), image]));
    written(
        &[json!([strong]), json!([code("x|y")])],
        "| {*a*![a b](u)*} | `x|y` |\n",
        &[(FIELD, "0/0/0/1/alt")],
    )
}

/// An extension that is copied from its source reports the class that its attributes lose.
#[test]
fn a_copied_extension_reports_its_lost_class() -> Result<(), Error> {
    let extension = json!({"type": "inline_extension", "name": "x.y", "version": "1",
        "source": {"form": "inline", "name": "custom", "body": "x"},
        "attrs": {"classes": ["c d"]}, "children": [], "fallback": [text("fb")]});
    written(
        &[
            json!([text("`"), extension, text("{.k}")]),
            json!([text("`x`"), soft()]),
        ],
        "| \\`:custom[x]{class=\"c d\"}\\{.k} | \\`x`  |\n",
        &[(FIELD, "0/0/1/attrs"), (NODE, "1/0/1")],
    )
}

fn with_attrs(mut node: Value, attrs: Value) -> Value {
    node["attrs"] = attrs;
    node
}

/// A repaired cell gives back what the first write already held.
#[test]
fn a_cell_beside_a_repaired_one_keeps_its_content() -> Result<(), Error> {
    let here = with_attrs(
        block("strong", &json!([text("here")])),
        json!({"id": "good", "classes": ["k", "a b"]}),
    );
    let named = with_attrs(code("b"), json!({"id": "attr"}));
    for (cell, source, losses) in [
        (
            json!([code("a"), named, code("c")]),
            "`ab`{#attr}`c`",
            vec![(NODE, "2/0/1")],
        ),
        (
            json!([here]),
            "*here*{#good .k .a .b}",
            vec![(FIELD, "2/0/0/attrs")],
        ),
        (
            json!([
                code("a"),
                with_attrs(code("b"), json!({"id": "g", "classes": ["a b"]}))
            ]),
            "`ab`{#g .a .b}",
            vec![(NODE, "2/0/1")],
        ),
        (
            json!([text("a "), block("small_caps", &json!([soft(), text("b")]))]),
            "a b",
            vec![(NODE, "2/0/1"), (NODE, "2/0/1/0")],
        ),
        (json!([text("foo "), hard()]), "foo \\ ", vec![]),
        (
            json!([text("a "), soft(), text("b")]),
            "a b",
            vec![(NODE, "2/0/1")],
        ),
    ] {
        written(
            &[json!([note(), soft()]), json!([code("v")]), cell],
            &format!("| {NOTE} | `v` | {source} |\n"),
            &[vec![(NODE, "0/0/1")], losses].concat(),
        )?;
    }
    Ok(())
}

/// Of the attributes that lose a class with a blank, the rest stays, and an alignment that no source holds stops no repair.
#[test]
fn a_lost_field_of_a_row_or_a_cell_keeps_the_repair() -> Result<(), Error> {
    let attrs = || json!({"id": "keep", "classes": ["a b"]});
    let cells = [json!([text("`x`")]), json!([text("`")]), json!([text("z")])];
    let (at_row, at_cell) = (
        "/children/0/children/0",
        "/children/0/children/0/children/2",
    );
    for (place, field, value, source, loss) in [
        (at_row, "attrs", attrs(), "z |{#keep .a .b}", "/0/0/0/attrs"),
        (
            at_cell,
            "attrs",
            attrs(),
            "{#keep .a .b} z |",
            "/0/0/0/2/attrs",
        ),
        (
            at_cell,
            "valign",
            json!("baseline"),
            "z |",
            "/0/0/0/2/valign",
        ),
    ] {
        let mut table = row(&cells);
        if let Some(node) = table.pointer_mut(place) {
            node[field] = value;
        }
        let gap = if source.starts_with('{') { "" } else { " " };
        check(
            &[table],
            &format!("| \\`x\\` | ` |{gap}{source}\n"),
            &[(FIELD, loss)],
        )?;
    }
    Ok(())
}

/// The recorded line of an untouched cell stays where its row is written again.
#[test]
fn a_repaired_row_keeps_its_recorded_lines() -> Result<(), Error> {
    let table = row(&[
        json!([text("a b")]),
        json!([note(), soft()]),
        json!([code("v")]),
    ]);
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let recorded = "| a | x | y |\n+ b | | |\n";
    for (align_tables, below) in [(false, "| |"), (true, "            |     |")] {
        let mut options = WriteOptions::default();
        options.align_tables = align_tables;
        options.layout = Some(parse_with_layout(recorded, &ParseOptions::default())?.layout);
        let source = Carve::new().write_with_diagnostics(&tree, &options)?.source;
        assert_eq!(source, format!("| a | {NOTE} | `v` |\n+ b | {below}\n"));
    }
    Ok(())
}

/// The rows of an aligned table come from one write, also where one of them cannot be repaired.
#[test]
fn an_aligned_table_with_a_lost_row_keeps_its_columns() -> Result<(), Error> {
    let cells = [
        json!([text("``[z](u)`c`"), comment("braced", "q %} r")]),
        json!([text("x")]),
    ];
    let [mut table, below] = cells.map(|cell| row(&[cell]));
    let rows = "/children/0/children";
    let below = below.pointer(rows).and_then(|rows| rows.get(0)).cloned();
    if let Some(rows) = table.pointer_mut(rows).and_then(Value::as_array_mut) {
        rows.extend(below);
    }
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&doc.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    options.align_tables = true;
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    let first = r"| \`\`\[z](u)\`c\`{% q %} r %} |";
    let second = format!("| x{} |", " ".repeat(first.len() - 5));
    assert_eq!(written.source, format!("{first}\n{second}\n"));
    Ok(())
}

/// A stray code span over the separator of two cells is found by the repair, and its texts are escaped.
#[test]
fn a_code_span_over_a_separator_takes_escapes_in_an_aligned_table() -> Result<(), Error> {
    let upper = row(&[json!([text("`x`")]), json!([code("v")])]);
    let mut table = row(&[json!([comment("braced", "q %} r")]), json!([text("x")])]);
    let rows = "/children/0/children";
    let upper = upper.pointer(rows).and_then(|rows| rows.get(0)).cloned();
    if let Some(rows) = table.pointer_mut(rows).and_then(Value::as_array_mut) {
        rows.splice(0..0, upper);
    }
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&doc.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    options.align_tables = true;
    let source = Carve::new().write_with_diagnostics(&tree, &options)?.source;
    let expected = "| \\`x\\`        | `v` |\n| {% q %} r %} | x   |\n";
    assert_eq!(source, expected);
    Ok(())
}

/// An escape that keeps a text does not stand where it joins two cells.
#[test]
fn an_escape_that_joins_two_cells_does_not_stand() -> Result<(), Error> {
    let cells = [json!([text("`x`"), link()]), json!([code("v")])];
    written(&cells, "| \\`x`[x](a`b) | `v` |\n", &[(NODE, "0/0")])
}

/// The table that would lose a cell keeps its texts, and the other blocks take their escapes.
#[test]
fn an_escape_that_joins_two_cells_stands_in_the_other_blocks() -> Result<(), Error> {
    let table = row(&[json!([text("`x`"), link()]), json!([code("v")])]);
    let above = block(
        "paragraph",
        &json!([text("`x` `v`"), comment("braced", "q %} r")]),
    );
    check(
        &[above, table],
        "\\`x\\` \\`v\\`{% q %} r %}\n\n| \\`x`[x](a`b) | `v` |\n",
        &[(FIELD, "/0/1/value"), (NODE, "/1/0/0/0/0")],
    )
}
