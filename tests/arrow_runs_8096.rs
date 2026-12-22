use carve::api::json::call;
use carve::api::{self, RenderOptions};
use carve::ast::SmartPunctuationKind;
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
fn arrow_runs_render_and_format_as_written() {
    let source = "a <-> b, a <--> b, a <---> b, a <=> b, a <==> b, a <===> b\na ---> b, a <=== b, a ===> b, a -> b, a <- b, a => b, a <= b\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).expect("render"),
        "<p>a &lt;-&gt; b, a ↔ b, a ⟷ b, a &lt;=&gt; b, a ⇔ b, a ⟺ b\na ⟶ b, a ⟸ b, a ⟹ b, a -&gt; b, a &lt;- b, a =&gt; b, a ≤ b</p>"
    );
    assert_eq!(fmt(source), source);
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
        "<p>a &lt;⟶ b, a &lt;⟹ b, a -⟶ b</p>"
    );
}

#[test]
fn longer_arrow_run_stays_text() {
    let parsed: Value = serde_json::from_str(&call(
        &json!({"call":"parse","source":"<====>"}).to_string(),
    ))
    .expect("parse response");
    assert!(!parsed.to_string().contains("left_right_double_arrow"));
    assert!(read_tree_value(parsed["ok"]["tree"].clone()).is_ok());
    let mut plain = RenderOptions::default();
    plain.smart_typography = false;
    assert_eq!(
        api::render("<====>", &plain).expect("plain render"),
        "<p>&lt;====&gt;</p>"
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

#[test]
fn long_arrow_keeps_its_kind_and_source_through_writer() {
    let source = "a ---> b, a <--- b, a <---> b, a ===> b, a <=== b, a <===> b\n";
    let parsed: Value =
        serde_json::from_str(&call(&json!({"call":"parse","source":source}).to_string()))
            .expect("parse response");
    let tree = &parsed["ok"]["tree"];
    for (kind, spelling) in [
        ("long_rightwards_arrow", "--->"),
        ("long_leftwards_arrow", "<---"),
        ("long_left_right_arrow", "<--->"),
        ("long_rightwards_double_arrow", "===>"),
        ("long_leftwards_double_arrow", "<==="),
        ("long_left_right_double_arrow", "<===>"),
    ] {
        assert!(
            tree.to_string().contains(&format!("\"kind\":\"{kind}\"")),
            "{kind}"
        );
        assert!(
            tree.to_string()
                .contains(&format!("\"source\":\"{spelling}\"")),
            "{spelling}"
        );
    }
    assert!(read_tree_value(tree.clone()).is_ok());
    let written: Value =
        serde_json::from_str(&call(&json!({"call":"write","tree":tree}).to_string()))
            .expect("write response");
    assert_eq!(written["ok"]["output"], source);
}

#[test]
fn new_arrow_kinds_keep_existing_public_discriminants_stable() {
    assert_eq!(SmartPunctuationKind::LeftDoubleQuote as usize, 12);
    assert_eq!(SmartPunctuationKind::EnDash as usize, 18);
    assert_eq!(SmartPunctuationKind::LongRightwardsArrow as usize, 19);
}

#[test]
fn a_shaft_of_one_character_leaves_the_comparison_behind_it() {
    // C2-I-115: `<->` is no run of the table, so the match goes on at its second bracket.
    let html = carve::api::Carve::new()
        .render("a <->= b\n", &carve::api::RenderOptions::default())
        .expect("the source renders");
    assert_eq!(html.trim_end(), "<p>a &lt;-≥ b</p>");
}
