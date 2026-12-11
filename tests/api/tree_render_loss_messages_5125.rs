//! carve-rs#5125: a tree render reports its losses with the same messages as
//! a source render (C2-H-054, C2-H-160).

use carve::reader::read_tree_json;
use carve::{RenderOptions, render_tree_with_diagnostics};

const TREE: &str = concat!(
    r#"{"type":"document","astVersion":"3.0","children":["#,
    r#"{"type":"paragraph","children":[{"type":"text","value":"a "},"#,
    r#"{"type":"raw_inline","format":"typst","value":"y"},"#,
    r#"{"type":"image","src":"javascript:x","alt":"i"},{"type":"text","value":" "},"#,
    r#"{"type":"link","href":"javascript:y","children":[{"type":"text","value":"l"}]}]},"#,
    r#"{"type":"raw_block","format":"latex","value":"x\n"}]}"#
);

#[test]
fn tree_render_losses_name_kind_format_and_variant() {
    let tree = read_tree_json(TREE).expect("tree");
    let rendered =
        render_tree_with_diagnostics(tree.document(), &RenderOptions::default()).expect("render");
    let messages: Vec<_> = rendered
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Dropped inline raw format \"typst\" while rendering HTML",
            "Blanked a denied image source",
            "Blanked a denied destination scheme",
            "Dropped block raw format \"latex\" while rendering HTML",
        ]
    );
}
