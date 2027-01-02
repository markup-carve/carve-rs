//! C2-H-201, C2-I-098: text exports charge and report the derived-text budget
//! for an abbreviation whose expansion the parse left off (carve-rs#5186).
use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};
use serde_json::Value;

fn case(id: &str) -> String {
    let text = std::fs::read_to_string(concat!(env!("OUT_DIR"), "/clause_cases.json")).unwrap();
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    let cases: Value = serde::Deserialize::deserialize(&mut de).unwrap();
    let list = cases.get("cases").unwrap_or(&cases);
    list.as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .and_then(|c| c["input"].as_str())
        .unwrap()
        .to_string()
}

const TARGETS: [Target; 3] = [Target::Markdown, Target::Plain, Target::Ansi];

#[test]
fn a_use_past_the_parse_budget_is_reported_once_in_each_text_export() {
    for id in ["CC-661", "CC-1475"] {
        let tree = api::parse(case(id).as_str(), &ParseOptions::default()).unwrap();
        for target in TARGETS {
            let written = export::export_to(target, &tree, &ExportOptions::default()).unwrap();
            let codes: Vec<_> = written
                .diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect();
            // C2-T-084: every use of `B` in CC-1475 stands past the budget.
            let expected: &[&str] = match (id, target) {
                ("CC-1475", Target::Markdown) => {
                    &["markdown-abbreviation-dropped", "derived-text-budget"]
                }
                _ => &["derived-text-budget"],
            };
            assert_eq!(codes, expected, "{id} {target:?}");
            assert_eq!(written.diagnostics[0].channel, "render-loss");
            let strict = {
                let mut value = ExportOptions::default();
                value.strict_losses = true;
                value
            };
            assert!(
                export::export_to(target, &tree, &strict).is_err(),
                "{id} {target:?}"
            );
        }
    }
    let tree = api::parse(case("CC-662").as_str(), &ParseOptions::default()).unwrap();
    for target in TARGETS {
        let written = export::export_to(target, &tree, &ExportOptions::default()).unwrap();
        assert!(written.diagnostics.is_empty(), "{target:?}");
    }
}

#[test]
fn a_later_expansion_that_fits_what_remains_still_draws_on_it() {
    let tree = api::parse(case("CC-1475").as_str(), &ParseOptions::default()).unwrap();
    let written = export::export_to(Target::Plain, &tree, &ExportOptions::default()).unwrap();
    assert!(
        written.output.ends_with("B C (zzzzzzzzzz)\n"),
        "{}",
        &written.output[written.output.len() - 40..]
    );
}

#[test]
fn a_decoded_tree_scales_the_budget_by_its_json_length_at_most() {
    let source = format!(
        "*[A]: {}\n\n{}\n",
        "x".repeat(100_000),
        ["A"; 300].join(" ")
    );
    let tree = api::parse(source.as_str(), &ParseOptions::default()).unwrap();
    let mut value: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    value["srcByteLength"] = Value::from(1_000_000_000_u64);
    let json = value.to_string();
    let decoded = api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap();
    let written = export::export_to(Target::Plain, &decoded, &ExportOptions::default()).unwrap();
    assert!(
        written.output.len() <= 8 * json.len() + source.len(),
        "{}",
        written.output.len()
    );
    assert_eq!(written.diagnostics.len(), 1);
}
