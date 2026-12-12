use carve::api::json::call;
use carve::api::{self, RenderOptions};
use carve::reader::read_tree_value;
use serde_json::{Value, json};

fn fmt(source: &str) -> String {
    let value: Value =
        serde_json::from_str(&call(&json!({"call":"format","source":source}).to_string()))
            .expect("format response");
    value["ok"]["source"]
        .as_str()
        .expect("formatted source")
        .to_string()
}

#[test]
fn arrow_runs_render_and_format_canonically() {
    let source = "a <-> b, a <--> b, a <---> b, a <=> b, a <==> b, a <===> b\na ---> b, a <=== b, a ===> b, a -> b, a <- b, a => b, a <= b\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).expect("render"),
        "<p>a ↔ b, a ↔ b, a ↔ b, a ⇔ b, a ⇔ b, a ⇔ b\na → b, a ⇐ b, a ⇒ b, a -&gt; b, a &lt;- b, a =&gt; b, a ≤ b</p>"
    );
    assert_eq!(
        fmt(source),
        "a <--> b, a <--> b, a <--> b, a <==> b, a <==> b, a <==> b\na --> b, a <== b, a ==> b, a -> b, a <- b, a => b, a <= b\n"
    );
}

#[test]
fn short_forms_and_code_remain_text() {
    let source = "-> <- => <= `a <===> b`\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).expect("render"),
        "<p>-&gt; &lt;- =&gt; ≤ <code>a &lt;===&gt; b</code></p>"
    );
}

#[test]
fn long_equals_run_without_arrow_remains_text() {
    let source = format!("{}\n", "=".repeat(32_768));
    let html = format!("<p>{}</p>", "=".repeat(32_768));
    assert_eq!(
        api::render(&source, &RenderOptions::default()).expect("render"),
        html
    );
}

#[test]
fn escaped_literal_prefix_does_not_consume_the_arrow() {
    let source = "a \\<---> b, a \\<===> b, a \\----> b\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).expect("render"),
        "<p>a &lt;→ b, a &lt;⇒ b, a -→ b</p>"
    );
}

#[test]
fn longer_arrow_run_has_canonical_ast_source() {
    let parsed: Value = serde_json::from_str(&call(
        &json!({"call":"parse","source":"<====>"}).to_string(),
    ))
    .expect("parse response");
    assert!(parsed.to_string().contains("\"source\":\"<==>\""));
    assert!(read_tree_value(parsed["ok"]["tree"].clone()).is_ok());
    let mut plain = RenderOptions::default();
    plain.smart_typography = false;
    assert_eq!(
        api::render("<====>", &plain).expect("plain render"),
        "<p>&lt;==&gt;</p>"
    );
    let tree = json!({"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"smart_punctuation","kind":"left_right_double_arrow","glyph":"⇔","source":"<====>"}
        ]}
    ]});
    assert!(read_tree_value(tree.clone()).is_err());
    let written: Value =
        serde_json::from_str(&call(&json!({"call":"write","tree":tree}).to_string()))
            .expect("write response");
    assert!(written.get("error").is_some());
}
