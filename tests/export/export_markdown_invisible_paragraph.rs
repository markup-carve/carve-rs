//! A paragraph that writes nothing must not change Markdown list spacing or marker alternation.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn a_comment_only_paragraph_before_body_writes_nothing() {
    assert_eq!(markdown("- {% c\n  d %}\n\n  Body.\n"), "- Body.\n");
}

#[test]
fn a_comment_only_paragraph_keeps_adjacent_lists_as_lists() {
    assert_eq!(
        markdown("- p\n\n  - a\n\n  {% c %}\n  - b\n"),
        "- p\n  - a\n  * b\n"
    );
    assert_eq!(markdown("- p\n\n  {% c %}\n  - b\n"), "- p\n  - b\n");
}
