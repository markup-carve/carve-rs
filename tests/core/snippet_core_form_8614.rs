//! carve#8614: a snippet copy in a fallback reads as the text written there (C2-N-091, C2-X-022).
use carve::api::json::call;
use serde_json::{Value, json};

fn html(request: &Value) -> String {
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    let html = answer.pointer("/ok/html").and_then(Value::as_str);
    html.unwrap_or_else(|| panic!("{request}: {answer}"))
        .to_string()
}

/// The caption of a claimed fence, which stands in the fallback of the fence.
fn caption(source: &str) -> String {
    let extensions = ["carve.glossary", "carve.term", "carve.fencedRender.mermaid"];
    let renderers: serde_json::Map<String, Value> = extensions
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let options = json!({"extensions": extensions, "renderers": renderers});
    let html =
        html(&json!({"call": "renderWithDiagnostics", "source": source, "options": options}));
    let (_, caption) = html.split_once("<figcaption>Cap ").unwrap();
    caption.split_once("</figcaption>").unwrap().0.to_string()
}

#[test]
fn a_copied_extension_keeps_its_language_attributes_and_empty_span() {
    let fence = "```mermaid\ngraph\n```\n^ Cap ";
    for (inline, expected) in [
        (
            ":term[:b[text]{:fr}]",
            r#"<span class="ext-term"><span class="ext-b" lang="fr">text</span></span>"#,
        ),
        (
            ":term[*:b[text]{.c n=v}*]",
            r#"<span class="ext-term"><strong><span class="ext-b c" n="v">text</span></strong></span>"#,
        ),
        (":term[]", r#"<span class="ext-term"></span>"#),
        (":term[]{.k}", r#"<span class="ext-term k"></span>"#),
    ] {
        let copied = caption(&format!("{{$s}}: {inline}\n\n{fence}{{{{ $s }}}}\n"));
        assert_eq!(copied, expected, "{inline}");
        assert_eq!(caption(&format!("{fence}{inline}\n")), expected, "{inline}");
    }
}

/// C2-X-082: the figure of a claimed fence takes the attributes of the extension.
#[test]
fn a_copied_captioned_fence_keeps_the_attributes_of_its_figure() {
    let text = |value: &str| json!([{"type": "text", "value": value}]);
    let declare =
        |name: &str| json!({"name": name, "version": "1", "required": false, "slots": []});
    let caption =
        json!({"type": "caption", "children": [{"type": "paragraph", "children": text("Cap")}]});
    let code =
        json!({"type": "code_block", "syntax": "mermaid", "value": "graph\n", "caption": caption});
    let fence = json!({"type": "block_extension", "name": "carve.fencedRender.mermaid", "version": "1",
        "attrs": {"classes": ["k"]}, "lang": "de", "dir": "rtl", "children": [], "fallback": [code],
        "source": {"form": "fence", "name": "mermaid", "body": "graph\n"}});
    let image = json!({"type": "image", "src": "a.png", "alt": "x", "longDescription": [fence]});
    let copy = json!({"type": "snippet_use", "mode": "inline", "name": "s"});
    let host = json!({"type": "inline_extension", "name": "ex.t", "version": "1", "children": [], "fallback": [copy]});
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [declare("carve.fencedRender.mermaid"), declare("ex.t")],
        "children": [{"type": "snippet_definition", "name": "s", "children": [image]},
            {"type": "paragraph", "children": [host]}]});
    let html = html(&json!({"call": "renderWithDiagnostics", "tree": tree}));
    assert!(
        html.contains(r#"<figure class="k" lang="de" dir="rtl">"#),
        "{html}"
    );
}

/// The entry of an index is a second copy of the term, so it takes no id of it (C2-N-092).
#[test]
fn an_index_entry_keeps_the_details_of_an_extension_but_no_id() {
    let options = json!({"extensions": ["carve.index"], "renderers": {"carve.index": "standard"}});
    for (term, entry) in [
        (
            ":b[x]{:fr #i .c}",
            r#"<li><span class="ext-b c" lang="fr">x</span> "#,
        ),
        ("*x*{#i}", "<li><strong>x</strong> "),
    ] {
        let source = format!(":index[{term}]\n\n::: index\n:::\n");
        let html =
            html(&json!({"call": "renderWithDiagnostics", "source": source, "options": options}));
        assert!(html.contains(entry), "{html}");
    }
}
