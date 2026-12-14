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
    let cases: Vec<Case> = serde_json::from_str(include_str!("capped_image_siblings_5981.json"))
        .expect("valid sibling cases");
    for case in cases {
        let tree =
            api::parse(&case.source, &ParseOptions::default()).expect("valid sibling source");
        let actual =
            api::render_tree(&tree, &RenderOptions::default()).expect("render sibling source");
        assert_eq!(actual, case.expected, "variant {}", case.id);
    }
}
