//! carve#7745: a supplied span mark with no eligible owner joins nothing.
use carve::reader::read_tree_json;
use carve::{RenderOptions, render_tree_with_diagnostics};
use serde_json::{Value, json};

fn cell(value: &str) -> Value {
    json!({"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":value}]}]})
}

fn mark(span: &str) -> Value {
    json!({"type":"table_cell","header":false,"children":[],"span":span})
}

fn row(cells: &[Value]) -> Value {
    json!({"type":"table_row","children":cells})
}

fn group(kind: &str, rows: &[Value]) -> Value {
    json!({"type":kind,"children":rows})
}

fn render(groups: &[Value]) -> String {
    let input = json!({"type":"document","astVersion":"3.0","children":[{"type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],"children":groups}]});
    let tree = read_tree_json(&input.to_string()).expect("valid supplied table");
    render_tree_with_diagnostics(tree.document(), &RenderOptions::default())
        .expect("render supplied table")
        .html
}

#[test]
fn a_row_mark_cannot_cross_a_group_boundary() {
    let html = render(&[
        group("table_head", &[row(&[cell("h"), cell("i")])]),
        group("table_body", &[row(&[mark("rowspan"), cell("b")])]),
    ]);
    assert_eq!(
        html,
        "<table>\n  <thead>\n    <tr><td>h</td><td>i</td></tr>\n  </thead>\n  <tbody>\n    <tr><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn a_column_mark_cannot_join_a_cell_covered_from_above() {
    let html = render(&[group(
        "table_body",
        &[
            row(&[cell("a"), cell("b")]),
            row(&[mark("rowspan"), mark("colspan")]),
        ],
    )]);
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td rowspan=\"2\">a</td><td>b</td></tr>\n    <tr></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn a_row_mark_cannot_join_a_wide_cell() {
    let html = render(&[group(
        "table_body",
        &[
            row(&[cell("a"), mark("colspan")]),
            row(&[mark("rowspan"), cell("b")]),
        ],
    )]);
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td colspan=\"2\">a</td></tr>\n    <tr><td>b</td></tr>\n  </tbody>\n</table>"
    );
}
