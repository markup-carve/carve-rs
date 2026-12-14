//! The capped-image sibling notes from carve-rs#5981 follow C2-I-089.
use carve::api::{self, ParseOptions, RenderOptions};

#[derive(serde::Deserialize)]
struct Case {
    id: usize,
    source: String,
    expected: String,
}

#[test]
fn capped_image_siblings_settle_under_their_own_reading() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("capped_image_siblings_5981.json")).unwrap();
    for case in cases {
        let tree = api::parse(&case.source, &ParseOptions::default()).unwrap();
        let actual = api::render_tree(&tree, &RenderOptions::default()).unwrap();
        assert_eq!(actual, case.expected, "variant {}", case.id);
    }
}
