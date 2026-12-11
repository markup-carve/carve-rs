//! carve#7738: a supplied count survives when marks do not join its axis.
use carve::reader::read_tree_json;
use carve::{RenderOptions, render_tree_with_diagnostics};

#[test]
fn mixed_imported_and_derived_spans() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"table","columns":[{"type":"table_column"},{"type":"table_column"},{"type":"table_column"}],"children":[{"type":"table_body","children":[{"type":"table_row","children":[{"type":"table_cell","header":false,"colspan":2,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"wide"}]}]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"c"}]}]}]},{"type":"table_row","children":[{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"a"}]}]},{"type":"table_cell","header":false,"span":"colspan","children":[]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"d"}]}]}]}]}]}]}"#;
    let tree = read_tree_json(input).expect("valid supplied table");
    let html = render_tree_with_diagnostics(tree.document(), &RenderOptions::default())
        .expect("render supplied table")
        .html;
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td colspan=\"2\">wide</td><td>c</td></tr>\n    <tr><td colspan=\"2\">a</td><td>d</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn imported_rowspans_shift_a_later_mark_to_its_owner() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"table","columns":[{"type":"table_column"},{"type":"table_column"},{"type":"table_column"},{"type":"table_column"}],"children":[{"type":"table_body","children":[{"type":"table_row","children":[{"type":"table_cell","header":false,"rowspan":2,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"X"}]}]},{"type":"table_cell","header":false,"rowspan":2,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"A"}]}]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"B"}]}]},{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"D"}]}]}]},{"type":"table_row","children":[{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"C"}]}]},{"type":"table_cell","header":false,"span":"rowspan","children":[]}]}]}]}]}"#;
    let tree = read_tree_json(input).expect("valid supplied table");
    let html = render_tree_with_diagnostics(tree.document(), &RenderOptions::default())
        .expect("render supplied table")
        .html;
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td rowspan=\"2\">X</td><td rowspan=\"2\">A</td><td>B</td><td rowspan=\"2\">D</td></tr>\n    <tr><td>C</td></tr>\n  </tbody>\n</table>"
    );
}
