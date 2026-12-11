//! The C2-H-043 line-block spacing in Markdown export, ported from carve-js.

use carve::api::{self, ParseOptions, RenderOptions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn keeps_internal_space_columns_and_tab_stops() {
    assert_eq!(
        markdown("::: |\nTwo roads    diverged\nAnd looked   down\n:::\n"),
        "Two roads\u{a0}\u{a0}\u{a0}\u{a0}diverged\\\nAnd looked\u{a0}\u{a0}\u{a0}down\n"
    );
    assert_eq!(
        markdown("::: |\ntab\tgap\nwide\t\tgap\n\tlead\n:::\n"),
        "tab gap\\\nwide\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}gap\\\n\u{a0}\u{a0}\u{a0}\u{a0}lead\n"
    );
}

#[test]
fn keeps_spaces_beside_a_hard_break() {
    assert_eq!(markdown("::: |\na  \\\nb\n:::\n"), "a\u{a0}\u{a0}\\\nb\n");
    assert_eq!(markdown("::: |\na  \\\n:::\n"), "a\u{a0}\u{a0}\n");
}

#[test]
fn keeps_verse_spacing_in_a_quote() {
    assert_eq!(markdown("> ::: |\n> a  b\n> :::\n"), "> a\u{a0}\u{a0}b\n");
}

#[test]
fn text_node_columns_match_carve_js_across_inline_boundaries() {
    assert_eq!(markdown("::: |\n{% c %} x\n:::\n"), "\u{a0}x\n");
    assert_eq!(
        markdown("::: |\n*ab*\tX\n:::\n"),
        "**ab**\u{a0}\u{a0}\u{a0}\u{a0}X\n"
    );
}

#[test]
fn invisible_inline_before_text_does_not_consume_line_lead() {
    assert_eq!(markdown("::: |\n{%x%} y\n:::\n"), "\u{a0}y\n");
    assert_eq!(
        api::render("::: |\n{%x%} y\n:::\n", &RenderOptions::default()).unwrap(),
        "<div class=\"line-block\">\n  <p>&nbsp;y</p>\n</div>"
    );
    assert_eq!(
        markdown("::: |\n{%x%}{%z%}\ty\n:::\n"),
        "\u{a0}\u{a0}\u{a0}\u{a0}y\n"
    );
    assert_eq!(markdown("::: |\n*ab* y\n:::\n"), "**ab** y\n");
}

#[test]
fn adjacent_text_nodes_keep_the_existing_gfm_escapes() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"line_block","children":[{"type":"line","children":[{"type":"text","value":"&"},{"type":"text","value":"amp;"}]}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "\\&amp;\n"
    );
}

#[test]
fn dropped_non_comment_inline_does_not_make_following_text_leading() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"line_block","children":[{"type":"line","children":[{"type":"raw_inline","format":"latex","value":"x"},{"type":"text","value":" x"}]}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "x\n"
    );
}

#[test]
fn empty_text_before_the_first_visible_text_keeps_its_lead() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"line_block","children":[{"type":"line","children":[{"type":"text","value":""},{"type":"text","value":" x"}]}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "\u{a0}x\n"
    );
    assert_eq!(
        api::render_tree(&tree, &RenderOptions::default()).unwrap(),
        "<div class=\"line-block\">\n  <p>&nbsp;x</p>\n</div>"
    );
}
