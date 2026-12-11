//! C2-B-238: escaped text backticks beside a code opener stay separate in a leaf label.

use carve::api::json::call;
use serde_json::{Value, json};

fn tree(source: &str) -> Value {
    let mut tree: Value = serde_json::from_str(&carve::tree_json(
        source,
        &carve::options::RenderOptions::default(),
    ))
    .unwrap();
    strip_positions(&mut tree);
    tree
}

fn strip_positions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("pos");
            map.values_mut().for_each(strip_positions);
        }
        Value::Array(values) => values.iter_mut().for_each(strip_positions),
        _ => {}
    }
}

fn write(tree: &Value) -> Value {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "writeWithDiagnostics", "tree": tree}).to_string(),
    ))
    .unwrap();
    response["ok"].clone()
}

fn check_readback(source: &str) {
    let parsed = tree(source);
    assert!(
        parsed["children"]
            .to_string()
            .contains("\"type\":\"leaf_extension\""),
        "{source}"
    );
    let written = write(&parsed);
    assert_eq!(written["diagnostics"], json!([]), "{source}");
    let back = tree(written["output"].as_str().unwrap());
    assert_eq!(back["children"], parsed["children"], "{source}");
}

#[test]
fn cc_2763_text_backtick_before_code() {
    let source = "::a[\\``]`]\n";
    let parsed = tree(source);
    let written = write(&parsed);
    assert_eq!(written["output"], source);
    assert_eq!(written["diagnostics"], json!([]));
    check_readback(source);
}

#[test]
fn nested_labels_and_raw_inline_keep_text_ticks() {
    for source in [
        "::a[\\`\\``]`]\n",
        "::a[\\`\\`\\``[ ]`]\n",
        "::a[*x\\``]`*]\n",
        "::a[[x\\``]`]{}]\n",
        "::a[\\`\\``]`{=html}]\n",
    ] {
        check_readback(source);
    }
}

#[test]
fn thousand_leaf_label_variants_read_back() {
    let prefixes = ["", "x", "*strong* ", "\\[", "q\\]"];
    let values = ["]", "[", "x]y", "[x]"];
    let suffixes = ["", " z", " *bold*", " \\]"];
    for index in 0..1000 {
        let prefix = prefixes[index % prefixes.len()];
        let value = values[(index / 5) % values.len()];
        let suffix = suffixes[(index / 20) % suffixes.len()];
        let text_ticks = "\\`".repeat(1 + (index / 400) % 3);
        let ticks = "`".repeat(1 + (index / 80) % 3);
        let line = format!("::a[{prefix}{text_ticks}{ticks}{value}{ticks}{suffix}]\n");
        let source = match (index / 80) % 5 {
            0 => line,
            1 => format!("- {line}"),
            2 => format!("> {line}"),
            3 => format!("::: box\n{line}:::\n"),
            _ => format!("[^n]: {line}"),
        };
        check_readback(&source);
    }
}
