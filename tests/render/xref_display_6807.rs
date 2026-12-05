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

#[test]
fn duplicate_target_and_captionless_panel_follow_first_target_and_empty_title() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../data/xref_display_6807.json")).expect("cases");
    let mut duplicate = cases[1]["tree"].clone();
    duplicate["children"]
        .as_array_mut()
        .expect("blocks")
        .insert(
            0,
            serde_json::json!({"type":"heading","level":1,"attrs":{"id":"e1"},
            "children":[{"type":"text","value":"Heading"}]}),
        );
    let mut panel = cases[6]["tree"].clone();
    panel["children"][0]["children"] = serde_json::json!([
        {"type":"table","attrs":{"id":"fig-x-a"},"columns":[],"children":[]}
    ]);
    for (tree, label) in [(duplicate, "Heading"), (panel, "")] {
        let response: Value = serde_json::from_str(&api::json::call(
            &serde_json::json!({"call":"render","tree":tree,"options":{"xrefDisplay":true}})
                .to_string(),
        ))
        .expect("JSON response");
        assert!(
            response["ok"]["html"]
                .as_str()
                .expect("HTML")
                .contains(&format!(
                    "<a href=\"#{}\">{label}</a>",
                    if label.is_empty() { "fig-x-a" } else { "e1" }
                )),
            "{response}"
        );
    }
}
