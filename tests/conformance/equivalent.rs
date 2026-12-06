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

/// C2-W-162: the `plus-attach` fixes of an input that attaches give exactly its plus-free form.
#[test]
fn c2_w_162_fixes_write_the_plus_free_form() {
    let path = format!("{}/spec-conformance/equivalent.json", env!("CARGO_MANIFEST_DIR"));
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_default())
        .unwrap_or(Value::Null);
    let mut failed = Vec::new();
    let mut checked = 0;
    for c in corpus["cases"].as_array().into_iter().flatten() {
        let attaches = c["clauses"]
            .as_array()
            .is_some_and(|clauses| clauses.iter().any(|id| id == "C2-B-252"));
        if !attaches {
            continue;
        }
        checked += 1;
        let mut text = c["input"].as_str().unwrap_or("").to_string();
        let mut fixes = carve::lint::plus_fixes(&text);
        fixes.sort_by_key(|fix| std::cmp::Reverse(fix.1));
        for (_, start, end, replacement) in fixes {
            text.replace_range(start..end, &replacement);
        }
        if text != c["equivalentInput"].as_str().unwrap_or("") {
            failed.push(c["id"].as_str().unwrap_or("?").to_string());
        }
    }
    assert!(checked > 0, "no attaching cases");
    assert!(failed.is_empty(), "fixes differ from the plus-free form: {failed:?}");
}

#[test]
fn c2_w_162_fix_offsets_count_in_the_authored_source() {
    let source = "\0\n\n- a\n+\ntext\n";
    let fixes = carve::lint::plus_fixes(source);
    assert_eq!(fixes.len(), 1);
    let (plus, start, end, text) = &fixes[0];
    assert_eq!(&source[*plus..=*plus], "+");
    assert_eq!(&source[*start..*end], "+\ntext");
    assert_eq!(text, "\n  text");
}
