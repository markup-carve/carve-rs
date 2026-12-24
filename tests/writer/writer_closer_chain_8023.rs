//! C2-W-088: a `{m` that opens nothing in the failed parse does not end the closer chain of a rescue round
//! (carve#8023).

use carve::api::json::call;
use serde_json::{Value, json};

fn chain(text: &str) -> Value {
    json!({"astVersion": "3.0", "type": "document", "children": [{"type": "paragraph", "children": [
        {"type": "superscript", "children": [
            {"type": "superscript", "children": [{"type": "text", "value": "^}"}]},
            {"type": "text", "value": text}
        ]}
    ]}]})
}

fn written(text: &str) -> String {
    let reply: Value = serde_json::from_str(&call(
        &json!({"call": "write", "tree": chain(text)}).to_string(),
    ))
    .expect("JSON reply");
    assert_eq!(reply["ok"]["diagnostics"], json!([]), "{reply}");
    reply["ok"]["output"].as_str().expect("output").to_string()
}

const UNITS: [(&str, &str); 3] = [
    ("^}x{^^}", "\\^}x{^^}"),
    ("^}{^x^}", "\\^}\\{^x\\^}"),
    ("^}x{__}", "\\^}x{__}"),
];

#[test]
fn the_chain_keeps_its_bytes() {
    for (unit, spelled) in UNITS {
        for n in [8, 256] {
            assert_eq!(
                written(&unit.repeat(n)),
                format!("{{^{{^\\^}}^}}{}^}}\n", spelled.repeat(n)),
                "{unit} x {n}"
            );
        }
    }
}

#[test]
fn a_chain_that_reaches_an_opening_brace_keeps_its_bytes() {
    assert_eq!(
        written("^}^}{^a^}^}"),
        "{^{^\\^}^}\\^}\\^}\\{^a\\^}\\^}^}\n"
    );
}
