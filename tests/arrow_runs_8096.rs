use carve::api::json::call;
use carve::api::{self, RenderOptions};
use serde_json::{Value, json};

fn fmt(source: &str) -> String {
    let value: Value =
        serde_json::from_str(&call(&json!({"call":"format","source":source}).to_string())).unwrap();
    value["ok"]["source"].as_str().unwrap().to_string()
}

#[test]
fn arrow_runs_render_and_format_canonically() {
    let source = "a <-> b, a <--> b, a <---> b, a <=> b, a <==> b, a <===> b\na ---> b, a <=== b, a ===> b, a -> b, a <- b, a => b, a <= b\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).unwrap(),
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
        api::render(source, &RenderOptions::default()).unwrap(),
        "<p>-&gt; &lt;- =&gt; ≤ <code>a &lt;===&gt; b</code></p>"
    );
}
