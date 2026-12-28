//! The render of a supplied table allocates by its cells, not by its span counts (carve-rs#6431).

use super::writer_losses_6350::BYTES;
use carve::api::{Carve, Error, RenderOptions, TreeReadOptions, decode_tree};
use serde_json::{Value, json};

fn cell(text: &str) -> Value {
    let text = json!({"type": "text", "value": text});
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": [text]}]})
}

fn spanned(text: &str, colspan: i64, rowspan: i64) -> Value {
    let mut cell = cell(text);
    cell["colspan"] = json!(colspan);
    cell["rowspan"] = json!(rowspan);
    cell
}

fn mark(span: &str) -> Value {
    json!({"type": "table_cell", "header": false, "span": span, "children": []})
}

/// The HTML of a table with these rows, and the bytes that its render allocates.
fn render(rows: &[Vec<Value>]) -> Result<(String, usize), Error> {
    let rows: Vec<_> = rows
        .iter()
        .map(|cells| json!({"type": "table_row", "children": cells}))
        .collect();
    let columns = vec![json!({"type": "table_column", "align": "left"}); 3];
    let table = json!({"type": "table", "columns": columns, "children": [{"type": "table_body", "children": rows}]});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let before = BYTES.get();
    let html = Carve::new().render_tree(&tree, &RenderOptions::default())?;
    Ok((html, BYTES.get() - before))
}

/// Each mix of counts and marks around a cell of `count` columns.
fn shapes(count: i64) -> [Vec<Vec<Value>>; 4] {
    let row = || vec![cell("x"), cell("y")];
    [
        vec![vec![spanned("a", count, 1), cell("b")]],
        vec![vec![spanned("a", count, 2), cell("b")], row()],
        vec![
            vec![spanned("a", count, 3), cell("b"), mark("colspan")],
            row(),
            row(),
        ],
        vec![
            vec![cell("t"), spanned("a", count, 2), spanned("b", count, 1)],
            vec![mark("rowspan"), cell("x")],
        ],
    ]
}

#[test]
fn a_span_count_costs_no_memory() -> Result<(), Error> {
    for (small, large) in shapes(1_000).iter().zip(&shapes(100_000_000)) {
        let (small_html, small_bytes) = render(small)?;
        let (large_html, large_bytes) = render(large)?;
        assert_eq!(small_html.replace("1000", "100000000"), large_html);
        assert!(
            large_bytes <= small_bytes * 2,
            "{small_bytes} bytes for 1,000 and {large_bytes} for 100,000,000: {large_html}"
        );
    }
    Ok(())
}

#[test]
fn a_count_beyond_any_memory_renders() -> Result<(), Error> {
    let (html, _) = render(&[vec![spanned("a", 9_000_000_000_000_000, 1), cell("b")]])?;
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td colspan=\"9000000000000000\" style=\"text-align: left;\">a</td><td>b</td></tr>\n  </tbody>\n</table>"
    );
    Ok(())
}
