//! `Tree::summary`, the 0.2 form of the 0.1.14 `Document::summary` (carve-rs#5175).

use carve::api::{self, ParseOptions, TreeSummary};

fn summary(source: &str) -> TreeSummary {
    api::parse(source, &ParseOptions::default())
        .unwrap()
        .summary()
}

#[test]
fn summary_of_a_paragraph() {
    let s = summary("private content");
    assert_eq!(s.root_blocks, 1);
    assert_eq!(s.footnote_definitions, 0);
    assert_eq!(s.frontmatter_blocks, 0);
    assert_eq!(s.source_bytes, 15);
}

#[test]
fn summary_counts_direct_children_only() {
    let mut source = String::from("---\ntitle: private\n---\n\nx[^n]\n\n[^n]: private note\n\n");
    for _ in 0..40 {
        source.push_str("> ");
    }
    source.push_str("private deep\n");
    let s = summary(&source);
    let doc = api::parse(source.as_str(), &ParseOptions::default()).unwrap();
    assert_eq!(s.root_blocks, doc.document().children.len());
    assert_eq!(s.footnote_definitions, 1);
    assert_eq!(s.frontmatter_blocks, 1);
    assert_eq!(s.source_bytes, source.len());
    let debug = format!("{s:?}");
    assert!(debug.len() < 256, "{debug}");
    assert!(!debug.contains("private"), "{debug}");
}

#[test]
fn summary_of_a_decoded_tree_without_source_length() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a"}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let s = tree.summary();
    assert_eq!(s.root_blocks, 1);
    assert_eq!(s.source_bytes, 0);
}
