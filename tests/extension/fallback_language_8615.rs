//! C2-X-035: a `lang` or a `dir` on an extension node wraps its fallback in an element, as an
//! `id`, a class or a pair does.
use serde_json::{Value, json};

fn render(document: &Value, options: &Value) -> Value {
    let mut request = json!({"call": "renderWithDiagnostics", "options": options});
    let field = if document.is_string() {
        "source"
    } else {
        "tree"
    };
    request[field] = document.clone();
    let reply = carve::api::json::call(&request.to_string());
    let reply: Value = serde_json::from_str(&reply).expect("reply");
    assert!(reply["ok"].is_object(), "{reply}");
    reply["ok"].clone()
}

/// A document with one extension per pair of fields, and the elements around each fallback.
fn wrappers(kind: &str) -> Vec<(Value, String)> {
    let text = json!([{"type": "text", "value": "a"}]);
    let block = kind == "block_extension";
    let paragraph = |children: Value| json!([{"type": "paragraph", "children": children}]);
    [
        (json!({"lang": "de"}), " lang=\"de\""),
        (json!({"dir": "rtl"}), " dir=\"rtl\""),
        (
            json!({"lang": "de", "dir": "rtl", "attrs": {"id": "i"}}),
            " id=\"i\" lang=\"de\" dir=\"rtl\"",
        ),
        (json!({"lang": ""}), " lang=\"\""),
        (json!({}), ""),
    ]
    .into_iter()
    .map(|(mut node, written)| {
        node["type"] = json!(kind);
        node["name"] = json!("ex.test");
        node["version"] = json!("1");
        node["children"] = json!([]);
        node["fallback"] = if block {
            paragraph(text.clone())
        } else {
            text.clone()
        };
        let html = match (block, written.is_empty()) {
            (_, true) => "<p>a</p>".to_string(),
            (true, false) => format!("<div{written}>\n  <p>a</p>\n</div>"),
            (false, false) => format!("<p><span{written}>a</span></p>"),
        };
        let children = if block {
            json!([node])
        } else {
            paragraph(json!([node]))
        };
        let tree = json!({"type": "document", "astVersion": "3.0", "children": children,
            "extensions": [{"name": "ex.test", "version": "1", "required": false, "slots": []}]});
        (tree, html)
    })
    .collect()
}

#[test]
fn a_language_or_a_direction_wraps_the_fallback() {
    for kind in ["block_extension", "inline_extension"] {
        for (tree, html) in wrappers(kind) {
            let report = render(&tree, &json!({}));
            assert_eq!(report["html"], html);
            let code = &report["diagnostics"][0]["code"];
            assert_eq!(code, "extension-fallback-rendered", "{html}");
        }
    }
}

#[test]
fn a_value_that_is_no_color_keeps_its_language_and_direction() {
    let options = json!({"extensions": ["carve.colorSwatch"],
        "renderers": {"carve.colorSwatch": "standard"}});
    let report = render(
        &json!(":color[nope]{:fr} :color[nope]{:} :color[nope]"),
        &options,
    );
    assert_eq!(
        report["html"],
        "<p><span lang=\"fr\">nope</span> <span lang=\"\">nope</span> nope</p>"
    );
    // The element stays where every attribute on it has a reserved name.
    let report = render(&json!(":color[nope]{data-marker=1}"), &options);
    assert_eq!(report["html"], "<p><span>nope</span></p>");
    let nope = json!([{"type": "text", "value": "nope"}]);
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "carve.colorSwatch", "version": "1", "required": false, "slots": ["value"]}],
        "children": [{"type": "paragraph", "children": [{"type": "inline_extension",
            "name": "carve.colorSwatch", "version": "1", "children": [], "props": {"value": "nope"},
            "slots": {"value": nope}, "fallback": nope, "lang": "de", "dir": "rtl"}]}]});
    assert_eq!(
        render(&tree, &options)["html"],
        "<p><span lang=\"de\" dir=\"rtl\">nope</span></p>"
    );
}

#[test]
fn the_language_above_a_fence_stands_on_the_element_around_its_fallback() {
    let options = json!({"extensions": ["carve.fencedRender.mermaid"], "mode": "static",
        "renderers": {"carve.fencedRender.mermaid": "standard"}});
    let fence = "{:fr}\n```mermaid\ngraph\n```";
    assert_eq!(
        render(&json!(fence), &options)["html"],
        "<div lang=\"fr\">\n  <pre><code class=\"language-mermaid\">graph\n</code></pre>\n</div>"
    );
    // C2-X-082: a captioned block keeps its figure and gets no element of its own.
    let html = render(&json!(format!("{fence}\n^ Cap")), &options)["html"].clone();
    let html = html.as_str().expect("HTML");
    assert!(html.starts_with("<figure lang=\"fr\">"), "{html}");
}
