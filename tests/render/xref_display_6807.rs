//! C2-H-096: the opt-in cross-reference display readiness cases from carve#6807.

use carve::api::{self, Options, decode_tree, render_tree};
use serde_json::Value;

#[test]
fn xref_display_readiness_cases() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../data/xref_display_6807.json")).expect("cases");
    for case in cases {
        let id = case["id"].as_str().expect("case id");
        let tree = decode_tree(&case["tree"].to_string()).expect(id);
        let mut opts = Options::default();
        opts.xref_display = true;
        if case["options"]["sections"] == false {
            opts.sections = false;
        }
        let expected = case["expected"]["html"].as_str().expect("expected HTML");
        assert_eq!(render_tree(&tree, &opts).expect(id), expected, "{id}");
        let response: Value = serde_json::from_str(&api::json::call(
            &serde_json::json!({"call":"render", "tree":case["tree"], "options":case["options"]})
                .to_string(),
        ))
        .expect("JSON response");
        assert_eq!(
            response["ok"]["html"], expected,
            "JSON boundary {id}: {response}"
        );
    }
}
