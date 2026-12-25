//! carve#8764, C2-W-117: a loss beside a verbatim span over a blank line is named at its own place, and a block that
//! reads back is not.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

const CELL: &str = "children/1/children/0/children/1/children/0/children/0/value";

fn losses(children: &Value) -> Vec<String> {
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": children });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .expect("a valid tree");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("a write");
    let entries = written.diagnostics.iter();
    entries
        .map(|e| format!("{} {}", e.code, e.path.clone().unwrap_or_default()))
        .collect()
}

fn paragraph(kind: &str, value: &str) -> Value {
    let mut leaf = json!({ "type": kind, "value": value });
    if kind == "math" {
        leaf["display"] = json!(false);
    }
    json!({ "type": "paragraph", "children": [leaf] })
}

fn math() -> Value {
    paragraph("math", "a\n\nb")
}

fn quote(children: &Value) -> Value {
    json!({ "type": "block_quote", "children": children })
}

fn table(first: &str, last: &str) -> Value {
    let row = |header: bool, cells: [&str; 2]| {
        let cells = cells.map(|value| {
            json!({ "type": "table_cell", "header": header, "children": [
                { "type": "cell_paragraph", "children": [{ "type": "text", "value": value }] },
            ] })
        });
        json!({ "type": "table_row", "children": cells })
    };
    json!({
        "type": "table",
        "columns": [{ "type": "table_column" }, { "type": "table_column" }],
        "children": [
            { "type": "table_head", "children": [row(true, ["A", "B"])] },
            { "type": "table_body", "children": [row(false, [first, last])] },
        ],
    })
}

#[test]
fn a_changed_cell_in_a_nested_quote_is_reported_beside_the_math_spans() {
    for value in ["b\r\nc", "b\r\n\u{FFFD}"] {
        let inner = quote(&json!([math(), table("1", value)]));
        assert_eq!(
            losses(&json!([quote(&json!([math(), inner]))])),
            [
                "structure-unspellable /children/0/children/0/children/0".to_string(),
                "structure-unspellable /children/0/children/1/children/0/children/0".to_string(),
                format!("field-unspellable /children/0/children/1/children/1/{CELL}"),
            ],
        );
    }
}

#[test]
fn a_block_that_reads_back_beside_a_math_span_is_not_reported() {
    let span = "structure-unspellable /children/0/children/0/children/0";
    for block in [
        table("1", "b\nc"),
        table("1", "b\n\u{FFFD}"),
        table("1", "b"),
    ] {
        assert_eq!(losses(&json!([quote(&json!([math(), block]))])), [span]);
        assert_eq!(
            losses(&json!([quote(&json!([
                math(),
                quote(&json!([math(), block]))
            ]))])),
            [
                span,
                "structure-unspellable /children/0/children/1/children/0/children/0"
            ],
        );
    }
}

/// The fence in the first span takes the blocks behind it in.
#[test]
fn a_block_that_a_math_span_takes_in_keeps_its_report() {
    let fence = paragraph("math", "a\n\n```\n\nb");
    let found = losses(&json!([quote(&json!([
        math(),
        quote(&json!([fence, table("1", "b c"), paragraph("text", "p")])),
    ]))]));
    for path in [1, 2] {
        let block = format!("structure-unspellable /children/0/children/1/children/{path}");
        assert!(found.contains(&block), "{found:?}");
    }
}

#[test]
fn a_block_is_not_taken_for_one_with_another_target() {
    let holder = paragraph("math", "a\n\n[l](a)\n\n```\n\nb");
    let link =
        json!({ "type": "link", "href": "b", "children": [{ "type": "text", "value": "l" }] });
    let taken = json!({ "type": "paragraph", "children": [link] });
    let found = losses(&json!([quote(&json!([
        math(),
        quote(&json!([holder, taken]))
    ]))]));
    let block = "structure-unspellable /children/0/children/1/children/1".to_string();
    assert!(found.contains(&block), "{found:?}");
}

#[test]
fn a_node_that_only_the_write_without_the_span_loses_is_not_reported() {
    let strong = json!({ "type": "strong", "children": [{ "type": "text", "value": "hi" }] });
    let children = json!([{ "type": "comment", "form": "line", "value": "c" }, { "type": "math", "display": false, "value": "a\n\nb" }, strong]);
    assert_eq!(
        losses(&json!([{ "type": "paragraph", "children": children }])),
        [
            "structure-unspellable /children/0/children/0",
            "structure-unspellable /children/0/children/1"
        ]
    );
}

/// The fence in the second span takes the break in, and the word `x` in a span of its own reads back.
#[test]
fn a_break_that_a_math_span_takes_in_is_reported_and_a_math_span_x_is_not() {
    let fence = paragraph("math", "a\n\n```\n\nb");
    let found = losses(&json!([quote(&json!([
        math(),
        quote(&json!([fence, { "type": "thematic_break" }])),
    ]))]));
    let block = "structure-unspellable /children/0/children/1/children/1".to_string();
    assert!(found.contains(&block), "{found:?}");
    let found = losses(&json!([quote(&json!([
        math(),
        quote(&json!([math(), paragraph("math", "x")])),
    ]))]));
    assert_eq!(found.len(), 2, "{found:?}");
}

/// C2-W-124: the loss is that of the span, not of the mark around it.
#[test]
fn a_math_span_in_a_mark_is_reported_and_not_the_mark() {
    let strong = json!({ "type": "strong", "children": [
        { "type": "math", "display": false, "value": "b\n\nc" }, { "type": "text", "value": "{" },
    ] });
    let paragraph =
        json!({ "type": "paragraph", "children": [{ "type": "text", "value": "a" }, strong] });
    assert_eq!(
        losses(&json!([paragraph])),
        ["structure-unspellable /children/0/children/1/children/0"]
    );
}

/// C2-B-010: a lone CR is no line end, so the cell reads back as it stands.
#[test]
fn a_lone_cr_in_a_data_table_cell_is_no_loss() {
    for value in ["x\ry\nz", "b\n\rc", "\rb\nc", "b\r\rc\n"] {
        assert_eq!(
            losses(&json!([math(), quote(&json!([table("1", value)]))])),
            ["structure-unspellable /children/0/children/0"],
            "{value:?}"
        );
    }
}

#[test]
fn data_tables_with_an_equal_cell_are_told_apart() {
    for (first, last) in [(" 1", "1"), ("1", " 1"), ("1", "2")] {
        let fence = paragraph("math", "a\n\n```\n\nb");
        assert_eq!(
            losses(&json!([table(first, "b\nc"), fence, table(last, "b\nc")])),
            [
                "structure-unspellable /children/1/children/0".to_string(),
                "structure-unspellable /children/2".to_string(),
                format!("field-unspellable /children/2/{CELL}"),
            ],
        );
    }
}
