//! carve#7367: a list ending in a blank-separated comment before a typed-opener paragraph (C2-W-154, C2-W-005).
use carve::api::json::call;
use serde_json::{Value, json};

fn api(request: &Value) -> Value {
    let r: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    r["ok"].clone()
}

fn tree(source: &str) -> Value {
    api(&json!({"call": "parse", "source": source}))["tree"].clone()
}

fn types(source: &str) -> Vec<String> {
    tree(source)["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap().to_string())
        .collect()
}

/// The formatted source, its diagnostic codes, and whether it reads back as the input tree.
fn reads_back(source: &str) -> (String, Vec<String>, bool) {
    let r = api(&json!({"call": "format", "source": source}));
    let out = r["source"]
        .as_str()
        .unwrap_or_else(|| panic!("{source:?}: {r}"))
        .to_string();
    let codes = r["diagnostics"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|e| e["code"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    let same = strip(tree(source)) == strip(tree(&out));
    (out, codes, same)
}

fn strip(mut v: Value) -> Value {
    match &mut v {
        Value::Object(m) => {
            m.remove("position");
            m.remove("pos");
            m.remove("srcByteLength");
            for x in m.values_mut() {
                *x = strip(x.take());
            }
        }
        Value::Array(a) => {
            for x in a.iter_mut() {
                *x = strip(x.take());
            }
        }
        _ => {}
    }
    v
}

#[test]
fn writes_the_one_space_departure_without_a_loss_diagnostic() {
    let source = " . q\n   | x |\n\n%% x\n ---toml\n";
    let expected = " . q\n\n   | x |\n\n   %% x\n\n ---toml\n";
    assert_eq!(types(source), ["list", "paragraph"]);
    assert_eq!(reads_back(source), (expected.to_string(), vec![], true));
    assert_eq!(reads_back(expected).0, expected);
}

#[test]
fn keeps_the_paragraph_below_sibling_endings() {
    for (source, container) in [
        (" - q\n\n   = h\n\n %% x\n ---toml\n", "list"),
        (" 1. q\n    | x |\n    ^ cap\n\n %% x\n ---toml\n", "list"),
        (" - a\n   - q\n     | x |\n\n %% x\n ---toml\n", "list"),
        (
            " :: t\n : q\n   | x |\n\n %% x\n ---toml\n",
            "definition_list",
        ),
        (" - q\n   | x |\n   %% x\n\n   %% y\n ---toml\n", "list"),
    ] {
        assert_eq!(types(source), [container, "paragraph"], "{source:?}");
        let (out, codes, same) = reads_back(source);
        assert!(codes.is_empty() && same, "{source:?} -> {out:?} {codes:?}");
        assert!(out.ends_with("\n\n ---toml\n"), "{source:?} -> {out:?}");
    }
}

#[test]
fn keeps_the_direct_spelling_without_a_blank_line_before_the_comment() {
    let source = "- | x |\n  %% x\n---toml\n";
    assert_eq!(reads_back(source), (source.to_string(), vec![], true));
    assert_eq!(
        reads_back("- | a | b |\n---yaml\nk: v\n---\n").0,
        "- | a | b |\n---yaml\nk: v\n---\n"
    );
}
