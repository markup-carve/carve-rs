//! carve#7738: a supplied count survives when marks do not join its axis.
use carve::reader::read_tree_json;
use carve::{Options, render_tree_with_diagnostics};

#[test]
fn mixed_imported_and_derived_spans() {
    let input = r#"{"type":"document","astVersion":"2.0","children":[{"type":"table","columns":[{"type":"table_column"},{"type":"table_column"},{"type":"table_column"}],"children":[{"type":"table_body","children":[{"type":"table_row","children":[{"type":"table_cell","header":false,"colspan":2,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"wide"}]}]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"c"}]}]}]},{"type":"table_row","children":[{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"a"}]}]},{"type":"table_cell","header":false,"span":"colspan","children":[]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"d"}]}]}]}]}]}]}"#;
    let tree = read_tree_json(input).unwrap();
    let html = render_tree_with_diagnostics(tree.document(), &Options::default()).unwrap().html;
    assert_eq!(html, "<table>\n  <tbody>\n    <tr><td colspan=\"2\">wide</td><td>c</td></tr>\n    <tr><td colspan=\"2\">a</td><td>d</td></tr>\n  </tbody>\n</table>");
}
