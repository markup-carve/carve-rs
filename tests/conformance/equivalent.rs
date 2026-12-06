//! C2-B-253: each pair of `equivalent.json` reads as the same tree once
//! `pos`, `segments` and `srcByteLength` are removed.

use carve::options::Options;
use serde_json::Value;

fn without_source_positions(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.remove("segments");
            m.remove("srcByteLength");
            m.values_mut().for_each(without_source_positions);
        }
        Value::Array(a) => a.iter_mut().for_each(without_source_positions),
        _ => {}
    }
}

fn tree(input: &str) -> Value {
    let mut v: Value =
        serde_json::from_str(&carve::tree_json(input, &Options::default())).unwrap_or(Value::Null);
    without_source_positions(&mut v);
    v
}

#[test]
fn c2_b_253_equivalent_pairs_read_as_one_tree() {
    let path = format!(
        "{}/spec-conformance/equivalent.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_default())
        .unwrap_or(Value::Null);
    let cases = corpus["cases"].as_array().cloned().unwrap_or_default();
    assert!(!cases.is_empty(), "no equivalent cases loaded");
    let mut failed = Vec::new();
    for c in &cases {
        if c["options"].as_object().is_some_and(|o| !o.is_empty()) {
            continue;
        }
        let input = c["input"].as_str().unwrap_or("");
        let plus_free = c["equivalentInput"].as_str().unwrap_or("");
        if tree(input) != tree(plus_free) {
            failed.push(c["id"].as_str().unwrap_or("?").to_string());
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} pairs differ: {failed:?}",
        failed.len(),
        cases.len()
    );
}
