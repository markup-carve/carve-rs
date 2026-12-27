//! C2-H-143, C2-H-165: the render, the exports and the change view write one text for a node outside the profile.

use carve::api::{self, Tree};
use carve::export::{self, ExportOptions};
use carve::options::{Profile, RenderOptions};

const RUBY: &str = r#"{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"x"}],"annotation":[{"type":"text","value":"y"}]}]}"#;
const CITATION: &str = r#"{"type":"citation_group","raw":"[@k]","children":[]}"#;
const NUMBER: &str = r#"{"type":"caption_number"}"#;
const INDEX: &str =
    r#"{"type":"inline_extension","name":"index","children":[{"type":"text","value":"term"}]}"#;

fn tree(block: &str, node: &str) -> Tree {
    let json = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{{block},"children":[{{"type":"text","value":"a "}},{node},{{"type":"text","value":" b"}}]}}]}}"#
    );
    api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap()
}

/// Asserts the text of `tree` in HTML, in plain text and as the new side of a change view.
fn check(tree: &Tree, profile: Profile, text: &str) {
    let mut options = RenderOptions::default();
    options.profile = profile;
    let mut exported = ExportOptions::default();
    exported.profile = profile;
    let html = api::render_tree(tree, &options).unwrap();
    assert_eq!(html, format!("<p>{text}</p>"));
    let plain = export::to_plain_text(tree, &exported).unwrap().output;
    assert_eq!(plain, format!("{text}\n"));
    let old = api::parse("", &api::ParseOptions::default()).unwrap();
    let diff = api::render_diff(&old, tree, &options).unwrap();
    assert!(diff.contains(&html), "{diff}");
}

#[test]
fn a_degraded_inline_node_writes_its_plain_text() {
    let span = |node: &str| format!(r#"{{"type":"span","children":[{node}]}}"#);
    for (node, text) in [(RUBY, "a x(y) b"), (CITATION, "a  b"), (NUMBER, "a  b")] {
        for profile in [Profile::Comment, Profile::Minimal] {
            check(&tree(r#""type":"paragraph""#, node), profile, text);
            check(&tree(r#""type":"paragraph""#, &span(node)), profile, text);
        }
    }
}

#[test]
fn a_degraded_block_writes_the_plain_text_of_its_nodes() {
    for (node, text) in [
        (RUBY, "# a x(y) b"),
        (CITATION, "# a  b"),
        (NUMBER, "# a  b"),
        (INDEX, "# a  b"),
    ] {
        for profile in [Profile::Comment, Profile::Minimal] {
            check(&tree(r#""type":"heading","level":1"#, node), profile, text);
        }
    }
}
