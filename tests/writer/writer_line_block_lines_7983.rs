//! markup-carve/carve#7983: a line of a line block opens nothing of its own. Behind a paragraph whose first line the
//! bare parse reads as a line block opener, a later line takes a backslash only where it would interrupt the
//! paragraph the tree holds (C2-W-092, C2-W-088; CC-3538, CC-3539).

use carve::api::{Carve, FormatOptions, ImportFormat, ImportOptions};

fn fmt(input: &str) -> String {
    Carve::new()
        .format(input, &FormatOptions::default())
        .expect("format")
        .to_string()
}

#[test]
fn list_marker_below_a_line_block_opener_stays_bare() {
    for source in [
        "\\::: |\n- x\n",
        "\\::: |\n1. x\n",
        "\\::: |\n+ x\n",
        "\\::: |\n> x\n",
        "> \\::: |\n> - x\n",
        "::: d\n\\::: |\n- x\n:::\n",
    ] {
        assert_eq!(fmt(source), source, "{source:?}");
    }
}

#[test]
fn interrupting_line_below_a_line_block_opener_keeps_its_escape() {
    for source in ["\\::: |\n\\```\n", "\\::: |\n\\| a | b |\n"] {
        assert_eq!(fmt(source), source, "{source:?}");
    }
}

#[test]
fn imported_line_block_keeps_list_markers_bare() {
    let html = "<div class=\"line-block\">\n  <p>::: |<br>\n- %% empty<br>\n- not a list<br>\n%% text, not a comment</p>\n</div>";
    let result = Carve::new()
        .import_document(html, &ImportOptions::new(ImportFormat::Html))
        .expect("import");
    assert_eq!(
        result.source,
        "::: line-block\n\\::: |\\\n- \\%% empty\\\n- not a list\\\n\\%% text, not a comment\n:::\n"
    );
}
