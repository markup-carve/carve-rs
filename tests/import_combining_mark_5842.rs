use carve::api::{self, RenderOptions, json::call};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Imported {
    source: String,
}

#[derive(Deserialize)]
struct Response {
    ok: Imported,
}

fn imported(format: &str, source: &str) -> String {
    let response: Response = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": format, "source": source}).to_string(),
    ))
    .expect("valid import response");
    response.ok.source
}

#[test]
fn nested_mark_closes_before_combining_text_5842() {
    let html = "<p><strong>a <em>b</em>ͅ c</strong></p>";
    let expected = "*a {/b/}ͅ c*\n";
    for (format, source) in [("html", html), ("gfm", "**a <em>b</em>ͅ c**")] {
        let output = imported(format, source);
        assert_eq!(output, expected, "{format}");
        assert_eq!(
            api::render(&output, &RenderOptions::default())
                .expect("valid imported source")
                .trim(),
            html
        );
    }
}
