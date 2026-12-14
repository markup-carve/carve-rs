use carve::api::json::call;
use serde_json::json;

#[test]
fn leading_empty_text_paragraph_keeps_its_source_line_and_leaf_loss() {
    let tree = json!({"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"text","value":""}]},
        {"type":"paragraph","children":[{"type":"code","value":"x"}]}
    ]});
    let result: serde_json::Value = serde_json::from_str(&call(&json!({"call":"writeWithDiagnostics","tree":tree}).to_string())).unwrap();
    assert_eq!(result["ok"]["output"], "\n\n\n`x`\n", "{result}");
    assert_eq!(result["ok"]["diagnostics"][0]["path"], "/children/0/children/0", "{result}");
}
