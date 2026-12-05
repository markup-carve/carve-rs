//! The public render-view call is a transient tree, not an interchange tree.

use carve::api::{self, Carve, Options};
use serde_json::{Value, json};

#[test]
fn render_view_call_and_supplied_tree_agree() {
    let source = "{$v}: X\n\n{{ $v }}\n";
    let options = Options::default();
    let parsed = api::parse(source, &options).unwrap();
    let from_source = api::render_view(source, &options).unwrap();
    let from_tree = Carve::new().render_view_tree(&parsed, &options).unwrap();
    assert_eq!(from_source, from_tree);
    assert_eq!(from_source["children"][1]["type"], "paragraph");
    assert_eq!(from_source["children"][1]["pos"]["startLine"], 3);
    assert_eq!(from_source["children"][1]["origin"]["use"]["startLine"], 3);
    assert!(
        from_source["children"][1]["children"][0]
            .get("origin")
            .is_none()
    );
    assert!(api::decode_tree(&from_source.to_string()).is_err());
    assert!(api::encode_tree(&parsed).contains("snippet_use"));
}

#[test]
fn json_boundary_returns_a_render_view() {
    let request = json!({"call":"renderView","source":"{$v}: X\n\n{{ $v }}\n"});
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert_eq!(reply["ok"]["tree"]["children"][1]["origin"]["name"], "v");
    assert_eq!(reply["ok"]["tree"]["children"][1]["pos"]["startLine"], 3);
}
