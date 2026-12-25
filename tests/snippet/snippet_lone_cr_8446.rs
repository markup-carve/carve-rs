//! A CR without an LF behind it is content of a snippet line (C2-B-010, C2-B-236, C2-B-237).
use carve::options::RenderOptions;

fn tree(source: &str) -> serde_json::Value {
    let text = carve::tree_json(source, &RenderOptions::default());
    serde_json::from_str(&text).unwrap_or_default()
}

#[test]
fn a_lone_cr_is_the_value_of_a_definition() {
    let tree = tree("{$v}: \r");
    let definition = &tree["children"][0];
    assert_eq!(definition["type"], "snippet_definition");
    assert_eq!(definition["children"][0]["value"], "\r");
    assert_eq!(definition["children"][0]["pos"]["startOffset"], 6);
    assert_eq!(carve::render("{$v}: \r", &RenderOptions::default()), "");
}

#[test]
fn a_cr_before_a_line_feed_is_no_value() {
    assert_eq!(tree("{$v}: \r\n")["children"][0]["type"], "paragraph");
}

#[test]
fn a_lone_cr_behind_a_use_makes_it_inline() {
    let tree = tree("{{ $v }}\r");
    let paragraph = &tree["children"][0];
    assert_eq!(paragraph["type"], "paragraph");
    assert_eq!(paragraph["children"][0]["mode"], "inline");
    assert_eq!(paragraph["children"][1]["value"], "\r");
}
