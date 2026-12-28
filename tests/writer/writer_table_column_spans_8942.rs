//! C2-W-117: a column span whose `<` a joined cell takes in has a report, and one that stands has none (carve#8942).
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn cell(children: &Value) -> Value {
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": children}]})
}

fn text(value: &str) -> Value {
    cell(&json!([{"type": "text", "value": value}]))
}

/// The content of a cell that no source can spell.
fn link_node() -> Value {
    json!({"type": "link", "href": "a`b", "children": [{"type": "text", "value": "x"}]})
}

fn link() -> Value {
    cell(&json!([link_node()]))
}

fn note() -> Value {
    text("`c` ^[n]")
}

fn tag(name: &str) -> Value {
    cell(&json!([{"type": "tag", "name": name}]))
}

fn mark() -> Value {
    json!({"type": "table_cell", "header": false, "span": "colspan", "children": []})
}

fn wide(mut cell: Value, count: u32) -> Value {
    cell["colspan"] = count.into();
    cell
}

/// The first line of the source of the row `cells` above a row of `columns` texts, and the paths of its reports of spans.
fn written(columns: usize, cells: &[Value]) -> Result<(String, Vec<String>), Error> {
    let below: Vec<_> = (0..columns).map(|_| text("p")).collect();
    let row = |cells: &[Value]| json!({"type": "table_row", "children": cells});
    let body = json!({"type": "table_body", "children": [row(cells), row(&below)]});
    let columns = vec![json!({"type": "table_column"}); columns];
    let tree = json!({"type": "document", "astVersion": "3.0",
        "children": [{"type": "table", "columns": columns, "children": [body]}]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths = written.diagnostics.iter().filter_map(|loss| {
        let path = loss.path.as_deref()?;
        let path = path.strip_prefix("/children/0/children/0/children/0/children/")?;
        path.ends_with("span").then(|| path.to_string())
    });
    let paths = paths.collect();
    let line = written.source.lines().next().unwrap_or_default();
    Ok((line.to_string(), paths))
}

/// The first `<` stands, and the second one is text in the last cell.
#[test]
fn an_escape_that_joins_other_cells_reports_their_span() -> Result<(), Error> {
    let row = [
        link(),
        wide(text("a`1"), 2),
        mark(),
        text("a`2"),
        wide(link(), 2),
        mark(),
        note(),
    ];
    let (line, spans) = written(7, &row)?;
    assert_eq!(
        line,
        r"| [x](a`b) | a\`1 | < | a\`2 | [x](a`b) | < | \`c` \^[n] |"
    );
    assert_eq!(spans, ["5/span"]);
    Ok(())
}

/// The name of the first tag gives the source a `<` of its own.
#[test]
fn a_mark_that_a_tag_gives_hides_no_lost_one() -> Result<(), Error> {
    let both = json!([{"type": "tag", "name": "a|b"}, {"type": "text", "value": " "}, link_node()]);
    let row = [
        tag("a|<|b"),
        link(),
        cell(&both),
        tag("a|<"),
        wide(link(), 2),
        mark(),
        tag("a|b"),
        text("z"),
        link(),
    ];
    let (line, spans) = written(9, &row)?;
    assert_eq!(
        line,
        "| #a|<|b | [x](a`b) | #a|b [x](a`b) | #a|< | [x](a`b) | < | #a|b | z | [x](a`b) |"
    );
    assert_eq!(spans, ["5/span"]);
    Ok(())
}

/// The marks that the writer adds for a count have one report, at the count.
#[test]
fn a_lost_count_is_reported_once() -> Result<(), Error> {
    let row = [wide(link(), 4), link(), text("w"), link(), text("w")];
    let (line, spans) = written(8, &row)?;
    assert_eq!(
        line,
        "| [x](a`b) | < | < | < | [x](a`b) | w | [x](a`b) | w |"
    );
    assert_eq!(spans, ["0/colspan"]);
    Ok(())
}

/// Each mark of the tree in a join is reported, and none behind it.
#[test]
fn a_mark_behind_a_join_has_no_report() -> Result<(), Error> {
    let row = [
        link(),
        mark(),
        tag("a|b"),
        mark(),
        note(),
        text("a`b"),
        text("z"),
        mark(),
        text("y"),
        mark(),
    ];
    assert_eq!(written(10, &row)?.1, ["1/span", "3/span"]);
    let row = [link(), text("x"), wide(note(), 2), link()];
    assert!(written(5, &row)?.1.is_empty());
    Ok(())
}

/// The tag reads as a text, and the last cell holds a `<` too.
#[test]
fn a_mark_beside_other_less_than_signs_has_no_report() -> Result<(), Error> {
    let row = [tag("<"), wide(text("z"), 2), mark(), text("<")];
    let (line, spans) = written(4, &row)?;
    assert_eq!(line, r"| #< | z | < | \< |");
    assert!(spans.is_empty(), "{spans:?}");
    // A paragraph in place of the cell paragraph is reported, but its text reads back.
    let mut less = text("<");
    less["children"][0]["type"] = "paragraph".into();
    let row = [tag("<"), wide(text("z"), 2), mark(), less.clone()];
    assert_eq!(written(4, &row)?, (line, Vec::new()));
    let row = [less, mark(), tag("<"), text("y")];
    let line = r"| \< | < | #< | y |".to_string();
    assert_eq!(written(4, &row)?, (line, Vec::new()));
    Ok(())
}

/// The report of a cell whose paragraphs are written as one does not name its span.
#[test]
fn a_lost_count_of_a_flattened_cell_is_reported() -> Result<(), Error> {
    let mut first = wide(link(), 4);
    let blocks = [link_node(), json!({"type": "text", "value": "b"})]
        .map(|node| json!({"type": "paragraph", "children": [node]}));
    first["children"] = json!(blocks);
    let row = [first, link(), text("w"), link(), text("w")];
    assert_eq!(written(8, &row)?.1, ["0/colspan"]);
    Ok(())
}
