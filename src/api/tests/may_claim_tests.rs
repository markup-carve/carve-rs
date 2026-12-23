use super::{Carve, ParseOptions, parse};
use serde_json::Value;

fn inputs() -> Vec<String> {
    let mut out = Vec::new();
    for (text, list) in [
        (
            include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")),
            "cases",
        ),
        (
            include_str!("../../../spec-conformance/examples.json"),
            "examples",
        ),
        (
            include_str!("../../../spec-conformance/extensions.json"),
            "cases",
        ),
    ] {
        let mut de = serde_json::Deserializer::from_str(text);
        de.disable_recursion_limit();
        let v: Value = serde::Deserialize::deserialize(&mut de).unwrap_or_default();
        for case in v.get(list).and_then(Value::as_array).into_iter().flatten() {
            if let Some(input) = case.get("input").and_then(Value::as_str) {
                out.push(input.to_string());
            }
        }
    }
    out
}

fn hosts() -> Vec<Carve> {
    use crate::api::StandardExtension;
    let all = [
        StandardExtension::Cite,
        StandardExtension::CodeGroup,
        StandardExtension::Details,
        StandardExtension::FencedRenderMermaid,
        StandardExtension::ImgFenceImage,
        StandardExtension::ImgFenceImg,
        StandardExtension::MathBlock,
        StandardExtension::Spoiler,
        StandardExtension::SpoilerBlock,
        StandardExtension::Tabs,
        StandardExtension::Wiki,
    ];
    let mut hosts = vec![Carve::new()];
    let mut every = Carve::new();
    for standard in &all {
        let name = standard.as_str();
        let _ = every.enable_standard(
            *standard,
            crate::api::StandardOptions::new().with_renderer(name != "carve.cite"),
        );
    }
    hosts.push(every);
    for standard in &all {
        let mut one = Carve::new();
        if one
            .enable_standard(*standard, crate::api::StandardOptions::new())
            .is_ok()
        {
            hosts.push(one);
        }
    }
    hosts
}

#[test]
fn the_tree_walk_agrees_with_the_wire_form_scan() {
    let hosts = hosts();
    let mut checked = 0;
    for input in inputs() {
        let Ok(tree) = parse(input.as_str(), &ParseOptions::default()) else {
            continue;
        };
        for host in &hosts {
            let scan = !host.claims_nothing() && host.claimable_in_json(tree.json());
            assert_eq!(host.may_claim(&tree), scan, "{input:?}");
            checked += 1;
        }
    }
    assert!(checked > 1000, "{checked}");
}
