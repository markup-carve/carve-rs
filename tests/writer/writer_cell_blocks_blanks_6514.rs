//! C2-W-012: a blank at the end of a block in a table cell stands inside the line that the cell is written as.
use crate::tree_losses::{block, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn written(blocks: &Value) -> Result<String, Error> {
    let cell = json!({"type": "table_cell", "header": false, "children": blocks});
    let row = block("table_row", &json!([cell]));
    let mut table = block("table", &json!([block("table_body", &json!([row]))]));
    table["columns"] = json!([{"type": "table_column"}]);
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [table]});
    let tree = decode_tree(&doc.to_string(), &TreeReadOptions::default())?;
    let options = WriteOptions::default();
    Ok(Carve::new().write_with_diagnostics(&tree, &options)?.source)
}

#[test]
fn a_blank_behind_a_block_stays_in_the_line() -> Result<(), Error> {
    let paragraph = |value: &str| block("paragraph", &json!([text(value)]));
    for (first, line) in [
        ("a", "| a b |\n"),
        ("a\t", "| a\t b |\n"),
        ("a ", "| a  b |\n"),
    ] {
        let blocks = json!([paragraph(first), paragraph("b")]);
        assert_eq!(written(&blocks)?, line, "{first:?}");
    }
    let quote = block("block_quote", &json!([paragraph("a ")]));
    assert_eq!(written(&json!([quote, paragraph("b")]))?, "| a  b |\n");
    Ok(())
}
