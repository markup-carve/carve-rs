//! Port of carve-js 35962834 (carve#7325): a bracket inside a code span does
//! not end the label of a leaf extension line (C2-B-238).

use carve::api::json::call;
use serde_json::{Value, json};

fn opts() -> carve::options::RenderOptions {
    carve::options::RenderOptions::default()
}

fn tree(source: &str) -> Value {
    let mut tree: Value = serde_json::from_str(&carve::tree_json(source, &opts())).unwrap();
    strip_positions(&mut tree);
    tree
}

fn strip_positions(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.values_mut().for_each(strip_positions);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_positions),
        _ => {}
    }
}

fn write(tree: &Value) -> Value {
    let r: Value = serde_json::from_str(&call(
        &json!({"call": "writeWithDiagnostics", "tree": tree}).to_string(),
    ))
    .unwrap();
    r["ok"].clone()
}

fn has_leaf(source: &str) -> bool {
    tree(source)["children"]
        .to_string()
        .contains("\"type\":\"leaf_extension\"")
}

#[test]
fn c2_b_238_readiness_cases() {
    for (case, source, html) in [
        (
            "CC-2727",
            "::kbd[`]`]\n",
            "<div class=\"ext-kbd\"><code>]</code></div>",
        ),
        (
            "CC-2728",
            "::a[`x[`]\n",
            "<div class=\"ext-a\"><code>x[</code></div>",
        ),
        (
            "CC-2729",
            "::m[$`a]`]\n",
            "<div class=\"ext-m\"><span class=\"math inline\" role=\"math\">\\(a]\\)</span></div>",
        ),
    ] {
        assert_eq!(carve::render(source, &opts()), html, "{case}");
        let t = tree(source);
        assert_eq!(t["children"][0]["type"], "leaf_extension", "{case}");
        let out = write(&t);
        assert_eq!(out["output"], source, "{case}");
        assert_eq!(out["diagnostics"], json!([]), "{case}");
    }
}

#[test]
fn c2_b_238_mixed_runs_and_escaped_or_unclosed_openers() {
    for (source, kind) in [
        ("::a[`a``]b`]\n", "leaf_extension"),
        ("::a[``a`]b``]\n", "leaf_extension"),
        ("::a[\\`x]\n", "leaf_extension"),
        ("::a[`x] tail\n", "paragraph"),
    ] {
        assert_eq!(tree(source)["children"][0]["type"], kind, "{source}");
    }
}

#[test]
fn c2_b_238_unmatched_runs_stay_line_local() {
    let t = tree(&"::a[`x]\n".repeat(1000));
    let children = t["children"].as_array().unwrap();
    assert_eq!(children.len(), 1000);
    assert!(children.iter().all(|c| c["type"] == "leaf_extension"));
}

#[test]
fn c2_b_238_other_leaf_hosts() {
    for source in [
        "[^n]: ::a[`]`]\n",
        ":: term\n: ::a[`]`]\n",
        "{.wide}\n::a[`]`]\n",
    ] {
        assert!(has_leaf(source), "{source}");
    }
}

fn variant(index: usize) -> (String, bool, bool) {
    let contents = ["]", "[", "x]y", "x[y", "x\\]y", "[x]", "a]b[c", "x"];
    let ticks = "`".repeat(1 + index % 4);
    let inner = contents[(index / 4) % contents.len()];
    let nested = "[".repeat((index / 32) % 4);
    let closing = "]".repeat(nested.len());
    let form = (index / 128) % 5;
    let span = format!("{ticks}{inner}{ticks}");
    let bodies = [
        format!("{nested}{span}{closing}"),
        format!("{nested}${span}{closing}"),
        format!("{nested}x\\]{span}{closing}"),
        format!("{nested}{ticks}x{closing}"),
        format!("{nested}{span}{closing}["),
    ];
    let line = format!("::a[v{index} {}]\n", bodies[form]);
    let source = match (index / 7) % 4 {
        0 => line,
        1 => format!("- {line}"),
        2 => format!("> {line}"),
        _ => format!("::: box\n{line}:::\n"),
    };
    (source, form != 4, form < 3 && index % 11 == 0)
}

#[test]
fn c2_b_238_thousand_sibling_labels() {
    for index in 0..1000 {
        let (source, should_open, roundtrip) = variant(index);
        let t = tree(&source);
        assert_eq!(has_leaf(&source), should_open, "{source}");
        if roundtrip {
            let out = write(&t);
            assert_eq!(out["diagnostics"], json!([]), "{source}");
            let back = tree(out["output"].as_str().unwrap());
            assert_eq!(back["children"], t["children"], "{source}");
        }
    }
}
