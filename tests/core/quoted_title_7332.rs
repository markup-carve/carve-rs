use carve::api::{Carve, ParseOptions};

#[test]
fn quoted_div_title_keeps_leading_space_and_position() {
    let source = "::: note \" leading\"\nx\n:::";
    let tree = Carve::new()
        .parse(source, &ParseOptions::default())
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&carve::api::encode_tree(&tree)).unwrap();
    let title = &value["children"][0]["title"][0];
    assert_eq!(title["value"], " leading");
    assert_eq!(title["pos"]["startOffset"], 10);
    assert_eq!(title["pos"]["endOffset"], 18);
}
