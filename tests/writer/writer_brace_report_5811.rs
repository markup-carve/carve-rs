//! C2-W-088: a brace held by read-back text does not report its kind.

use carve::api::json::call;
use serde_json::{Value, json};

fn write(tree: &Value) -> String {
    let reply: Value =
        serde_json::from_str(&call(&json!({"call": "write", "tree": tree}).to_string()))
            .expect("JSON reply");
    assert_eq!(reply["ok"]["diagnostics"], json!([]), "{reply}");
    reply["ok"]["output"].as_str().expect("output").to_string()
}

#[test]
fn a_held_brace_does_not_spread_the_kind() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"paragraph","children":[{"type":"highlight","children":[
            {"type":"emphasis","children":[{"type":"text","value":"x"}]},
            {"type":"text","value":"=}{={=}{^"}
        ]}]}
    ]});
    assert_eq!(write(&tree), "{=/x/\\=}\\{=\\{\\=}{^=}\n");
}

#[test]
fn a_reported_brace_escapes_its_whole_kind() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"paragraph","children":[{"type":"superscript","children":[
            {"type":"superscript","children":[{"type":"text","value":"x"}]},
            {"type":"text","value":"{^}{^{_"}
        ]}]}
    ]});
    assert_eq!(write(&tree), "{^{^x^}\\{\\^}\\{^\\{_^}\n");
}
