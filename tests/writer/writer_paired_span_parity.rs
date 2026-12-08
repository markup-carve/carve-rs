use carve::api::{self, Carve, WriteOptions};
use serde_json::json;

fn supplied(children: &serde_json::Value, expected: &str) {
    let value = json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [{"type": "paragraph", "children": children}]
    });
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(written.diagnostics.len(), 0, "{:?}", written.diagnostics);
    assert_eq!(written.output, expected);
}

#[test]
fn nested_pair_braces_outer_form_when_content_can_pair() {
    supplied(
        &json!([{"type": "strong", "children": [{"type": "emphasis", "children": [
            {"type": "text", "value": "a {*"}
        ]}]}]),
        "{*/a {*/*}\n",
    );
    supplied(
        &json!([{"type": "strong", "children": [{"type": "emphasis", "children": [
            {"type": "text", "value": "a/a {* z"}
        ]}]}]),
        "{*{/a/a {* z/}*}\n",
    );
    supplied(
        &json!([{"type": "strong", "children": [{"type": "emphasis", "children": [
            {"type": "text", "value": "a {* /b"}
        ]}]}]),
        "{*{/a {* /b/}*}\n",
    );
}

#[test]
fn span_bracket_kind_reaches_text_after_sibling_spans() {
    // carve#7701: once the bare parse reports `[`, every potential `[` opener
    // of the paragraph takes the bulk escape (C2-W-088), text after the spans included.
    let span = |value| {
        json!({"type": "span", "attrs": {"classes": ["c"]},
        "children": [{"type": "text", "value": value}]})
    };
    supplied(
        &json!([span("["), span("]"), span("["), {"type": "text", "value": "[x]"}]),
        "[\\[]{.c}[\\]]{.c}[\\[]{.c}\\[x]\n",
    );
    supplied(
        &json!([span("["), {"type": "text", "value": "a[b]"}]),
        "[\\[]{.c}a[b]\n",
    );
    supplied(
        &json!([span("["), {"type": "text", "value": "[[]"}]),
        "[\\[]{.c}[[]\n",
    );
    supplied(
        &json!([{"type": "text", "value": "["}, span("["), {"type": "text", "value": "[x]"}]),
        "[[\\[]{.c}[x]\n",
    );
    supplied(
        &json!([
            {"type": "text", "value": "["}, span("["), span("]"), span("["),
            {"type": "text", "value": "[x]"}
        ]),
        "\\[[\\[]{.c}[\\]]{.c}[\\[]{.c}\\[x]\n",
    );
    supplied(
        &json!([
            {"type": "text", "value": "*/"}, span("["), span("]"),
            {"type": "span", "attrs": {"classes": ["d"]}, "children": [span("[")]},
            {"type": "text", "value": "[x]"}
        ]),
        "*/[\\[]{.c}[\\]]{.c}[[\\[]{.c}]{.d}\\[x]\n",
    );
}
