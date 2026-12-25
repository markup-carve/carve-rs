//! C2-W-117: a node that loses its own structure and one of its fields is reported for both.

use carve::api::{self, Carve, Entry, ImportFormat, ImportOptions, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

const CELL: &str = "/children/0/children/0/children/0/children/0";

fn losses(diagnostics: &[Entry]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")))
        .collect()
}

fn write(children: &Value) -> Result<(String, Vec<String>), Failure> {
    let document = json!({"type": "document", "astVersion": "3.0", "children": children});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    Ok((written.source, losses(&written.diagnostics)))
}

/// A table with one cell of these fields.
fn table(mut cell: Value, children: &Value) -> Value {
    cell["type"] = "table_cell".into();
    cell["header"] = false.into();
    cell["children"] = children.clone();
    json!([{"type": "table", "columns": [{"type": "table_column"}],
        "children": [{"type": "table_body", "children": [{"type": "table_row", "children": [cell]}]}]}])
}

fn paragraph(value: &str) -> Value {
    json!({"type": "paragraph", "children": [{"type": "text", "value": value}]})
}

#[test]
fn a_cell_of_an_html_table_reports_its_blocks_and_its_alignment() -> Result<(), Failure> {
    let html = "<table><tr><td valign=\"baseline\"><p>a</p><p>b</p></td></tr></table>";
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Html;
    let imported = Carve::new().import_document(html, &options)?;
    assert_eq!(imported.source, "| a b |\n");
    assert_eq!(
        losses(&imported.diagnostics),
        [
            format!("structure-unspellable {CELL}"),
            format!("field-unspellable {CELL}/valign"),
        ]
    );
    Ok(())
}

#[test]
fn a_flattened_cell_reports_itself_and_its_fields() -> Result<(), Failure> {
    let two = json!([paragraph("a"), paragraph("b")]);
    let line_feed = json!([paragraph("a\nb")]);
    let baseline = json!({"valign": "baseline"});
    let cell = "structure-unspellable ";
    let valign = "field-unspellable /valign";
    let value = "field-unspellable /children/0/children/0/value";
    let one = json!([{"type": "cell_paragraph", "children": [{"type": "text", "value": "a"}]}]);
    for (fields, children, source, expected) in [
        (&baseline, &two, "| a b |\n", &[cell, valign][..]),
        (&json!({}), &two, "| a b |\n", &[cell]),
        (&baseline, &one, "| a |\n", &[valign]),
        // A delimited table keeps the line feed.
        (
            &json!({}),
            &line_feed,
            "{table header-rows=0}\n```csv\n\"a\nb\"\n```\n",
            &[cell],
        ),
        (&baseline, &line_feed, "| a b |\n", &[cell, valign, value]),
        (
            &json!({"attrs": {"keyValues": [["k", "a\nb"]]}}),
            &two,
            "|{k=\"a b\"} a b |\n",
            &[cell, "field-unspellable /attrs/keyValues/0/1"],
        ),
    ] {
        let expected: Vec<String> = expected
            .iter()
            .filter_map(|loss| loss.split_once(' '))
            .map(|(code, step)| format!("{code} {CELL}{step}"))
            .collect();
        let written = write(&table(fields.clone(), children))?;
        assert_eq!(
            written,
            (source.to_string(), expected),
            "{fields} {children}"
        );
    }
    Ok(())
}

#[test]
fn a_flattened_cell_reports_the_texts_that_do_not_read_back() -> Result<(), Failure> {
    let text = |value: &str| json!({"type": "text", "value": value});
    for (field, children, source, value) in [
        // A quoted cell of a delimited table keeps a line feed, but not a carriage return.
        (
            json!({"scope": "row"}),
            json!([paragraph("a\r\nb")]),
            "{table header-rows=0}\n```csv\n\"a\r\nb\"\n```\n",
            "children/0/children/0",
        ),
        (
            json!({"valign": "baseline"}),
            json!([{"type": "div", "title": [text("a\nb")], "children": []}]),
            "| a b |\n",
            "children/0/title/0",
        ),
        (
            json!({"valign": "baseline"}),
            json!([{"type": "paragraph", "children": [text("a"), text("b\nc")]}]),
            "| ab c |\n",
            "children/0/children/1",
        ),
    ] {
        let name = if field.get("scope").is_some() {
            "scope"
        } else {
            "valign"
        };
        let expected = vec![
            format!("structure-unspellable {CELL}"),
            format!("field-unspellable {CELL}/{name}"),
            format!("field-unspellable {CELL}/{value}/value"),
        ];
        assert_eq!(
            write(&table(field, &children))?,
            (source.to_string(), expected)
        );
    }
    Ok(())
}

#[test]
fn a_table_that_the_source_does_not_hold_reports_no_text() -> Result<(), Failure> {
    let inner = table(json!({"valign": "baseline"}), &json!([paragraph("a\nb")]));
    let written = write(&json!([
        {"type": "include", "path": "x.crv", "file": "x.crv", "children": inner},
    ]))?;
    let losses = vec![format!("structure-unspellable {CELL}/children/0")];
    assert_eq!(written, ("{{ x.crv }}\n".to_string(), losses));
    Ok(())
}

#[test]
fn a_decorative_image_that_loses_its_tooltip_loses_nothing_else() -> Result<(), Failure> {
    let (_, losses) = write(&json!([{"type": "paragraph", "children": [
        {"type": "image", "src": "x", "decorative": true, "tooltip": "a\nb"},
        {"type": "text", "value": "q"},
    ]}]))?;
    assert_eq!(losses, ["field-unspellable /children/0/children/0/tooltip"]);
    Ok(())
}

#[test]
fn a_node_that_a_lost_field_makes_different_is_reported_for_its_fields_alone() -> Result<(), Failure>
{
    let written = write(&json!([
        {"type": "raw_block", "format": "a b", "value": "x"},
        {"type": "comment", "form": "block", "value": "c"},
    ]))?;
    let losses = [
        "field-unspellable /children/0/value",
        "field-unspellable /children/0/format",
    ];
    assert_eq!(
        written,
        (
            "```=a b\nx\n```\n%%%\nc\n%%%\n".to_string(),
            losses.map(String::from).to_vec()
        )
    );
    Ok(())
}
