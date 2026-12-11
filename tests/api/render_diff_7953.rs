//! C2-H-220 and C2-H-221: the pair budget and the earliest tie past the common runs (carve#7953).
use carve::api::{self, RenderOptions};
use serde_json::Value;

const CASES: &str = include_str!("../fixtures/render_diff/diff-render-7953.json");

#[test]
fn dr_022_to_dr_025_match_the_spec_cases() {
    let file: Value = serde_json::from_str(CASES).unwrap();
    let opts = RenderOptions::default();
    for case in file["cases"].as_array().unwrap() {
        let old = api::parse(case["before"].as_str().unwrap(), &opts.parse_options()).unwrap();
        let next = api::parse(case["after"].as_str().unwrap(), &opts.parse_options()).unwrap();
        let html = api::render_diff(&old, &next, &opts).unwrap();
        assert_eq!(
            html,
            case["expected"]["html"].as_str().unwrap(),
            "{}",
            case["id"]
        );
    }
}

#[test]
fn unrelated_paragraphs_past_the_budget_are_one_deletion_and_one_insertion() {
    let opts = RenderOptions::default();
    let old = api::parse(&format!("{}\n", "a ".repeat(4_000)), &opts.parse_options()).unwrap();
    let next = api::parse(
        &format!("{}\n", "x_a_ ".repeat(1_600)),
        &opts.parse_options(),
    )
    .unwrap();
    let html = api::render_diff(&old, &next, &opts).unwrap();
    assert!(
        html.starts_with("<p><del class=\"carve-diff\">a a "),
        "{}",
        &html[..80]
    );
    assert_eq!(html.matches("<del ").count(), 1);
    assert_eq!(html.matches("<ins ").count(), 1);
}
