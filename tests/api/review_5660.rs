use carve::api::json;
use serde_json::{Value, json};

fn call(request: &Value) -> Value {
    serde_json::from_str(&json::call(&request.to_string())).expect("JSON response")
}

#[test]
fn list_table_keeps_authored_style_before_generated_alignment() {
    let answer = call(&json!({
        "call": "render",
        "source": "{aligns=\"center\"}\n::: list-table\n- -{style=\"color:red\"} A\n  - B\n:::\n",
        "options": {
            "extensions": ["carve.listTable"],
            "renderers": {"carve.listTable": "standard"},
        },
    }));
    let html = answer["ok"]["html"].as_str().expect("rendered HTML");
    assert!(
        html.contains("<td style=\"color:red; text-align: center;\">A</td>"),
        "{html}"
    );
}

#[test]
fn prefixed_radio_names_are_mapped_once() {
    for (source, extension, group) in [
        (
            ":::: tabs\n::: tab \"A\"\nBody.\n:::\n::::\n",
            "carve.tabs",
            "tabs-1",
        ),
        (
            "::: code-group\n```js [NPM]\nnpm i\n```\n:::\n",
            "carve.codeGroup",
            "codegroup-1",
        ),
    ] {
        let answer = call(&json!({
            "call": "render", "source": source,
            "options": {"idPrefix": "p-", "extensions": [extension], "renderers": {extension: "standard"}},
        }));
        let html = answer["ok"]["html"].as_str().expect("rendered HTML");
        assert!(html.contains(&format!("name=\"p-{group}\"")), "{html}");
        assert!(!html.contains(&format!("name=\"p-p-{group}\"")), "{html}");
    }
}

#[test]
fn standard_renderer_does_not_restore_filtered_class() {
    let options = json!({
        "extensions": ["carve.details"],
        "renderers": {"carve.details": "standard"},
    });
    let parsed = call(&json!({
        "call": "parse", "source": "::: details \"A\"\nBody.\n:::\n",
        "options": {"extensions": ["carve.details"]},
    }));
    let mut tree = parsed["ok"]["tree"].clone();
    tree["children"][0]["attrs"] = json!({"classes": ["javascript:x", "safe"]});
    let answer = call(&json!({"call": "render", "tree": tree, "options": options}));
    let html = answer["ok"]["html"].as_str().expect("rendered HTML");
    assert!(html.contains("class=\"safe\""), "{html}");
    assert!(!html.contains("javascript:x"), "{html}");
}

#[test]
fn list_table_keeps_authored_source_line_where_it_is_not_replaced() {
    let source = "{data-source-line=42}\n::: list-table\n- -{data-source-line=77} A\n  - B\n:::\n";
    for (enabled, table_line) in [(false, "42"), (true, "1")] {
        let answer = call(&json!({
            "call": "render", "source": source,
            "options": {
                "sourceLines": enabled,
                "extensions": ["carve.listTable"],
                "renderers": {"carve.listTable": "standard"},
            },
        }));
        let html = answer["ok"]["html"].as_str().expect("rendered HTML");
        assert!(
            html.starts_with(&format!("<table data-source-line=\"{table_line}\">")),
            "{html}"
        );
        assert!(
            html.contains("<td data-source-line=\"77\">A</td>"),
            "{html}"
        );
    }
}

#[test]
fn math_role_stays_before_generated_source_line() {
    let answer = call(&json!({
        "call": "render", "source": "```math\nx\n```",
        "options": {
            "sourceLines": true,
            "extensions": ["carve.mathBlock"],
            "renderers": {"carve.mathBlock": "standard"},
        },
    }));
    assert_eq!(
        answer["ok"]["html"],
        "<div class=\"math display\" role=\"math\" data-source-line=\"1\">\\[x\\]</div>"
    );
    let authored = call(&json!({
        "call": "render", "source": "{data-source-line=77}\n```math\nx\n```",
        "options": {
            "extensions": ["carve.mathBlock"],
            "renderers": {"carve.mathBlock": "standard"},
        },
    }));
    assert_eq!(
        authored["ok"]["html"],
        "<div class=\"math display\" data-source-line=\"77\" role=\"math\">\\[x\\]</div>"
    );
}

#[test]
fn disclosure_title_trims_its_edges() {
    for (source, summary) in [
        ("::: details \"  More  \"\nx\n:::\n", "More"),
        ("::: details \"  *X*  \"\nx\n:::\n", "<strong>X</strong>"),
    ] {
        let answer = call(&json!({
            "call": "render", "source": source,
            "options": {
                "extensions": ["carve.details"],
                "renderers": {"carve.details": "standard"},
            },
        }));
        let html = answer["ok"]["html"].as_str().expect("rendered HTML");
        assert!(
            html.contains(&format!("<summary>{summary}</summary>")),
            "{html}"
        );
    }

    let parsed = call(&json!({
        "call": "parse", "source": "::: details \"A\"\nx\n:::\n",
        "options": {"extensions": ["carve.details"]},
    }));
    let mut tree = parsed["ok"]["tree"].clone();
    tree["children"][0]["slots"]["title"] = json!([{"type": "text", "value": "   "}]);
    let answer = call(&json!({
        "call": "render", "tree": tree,
        "options": {
            "extensions": ["carve.details"],
            "renderers": {"carve.details": "standard"},
        },
    }));
    let html = answer["ok"]["html"].as_str().expect("rendered HTML");
    assert!(html.contains("<summary>Details</summary>"), "{html}");
}

#[test]
fn integral_citation_replaces_authored_mode_attribute() {
    use carve::api::{Carve, RenderOptions, extensions};
    let source = ":cite[doe]{mode=author-in-text data-cite-mode=custom}\n\n::: references\n:: doe\n: Doe.\n:::\n";
    let mut host = Carve::new();
    host.register(extensions::citations(
        extensions::CitationsOptions::default(),
    ))
    .expect("citations register");
    let html = host
        .render(source, &RenderOptions::default())
        .expect("citations render");
    assert!(html.contains("data-cite-mode=\"integral\""), "{html}");
    assert!(!html.contains("data-cite-mode=\"custom\""), "{html}");
    assert!(html.contains("href=\"#ref-doe\""), "{html}");
}

#[test]
fn collapsible_toc_keeps_one_open_attribute() {
    let tree = json!({
        "type": "document", "astVersion": "3.0", "srcByteLength": 0,
        "children": [{
            "type": "block_extension", "name": "carve.toc", "version": "1",
            "children": [], "fallback": [],
            "attrs": {"keyValues": [["open", ""]]},
            "props": {"collapsible": true, "open": true, "summary": "Contents"},
            "slots": {"list": []},
        }],
        "extensions": [{"name": "carve.toc", "version": "1", "required": false, "slots": ["list"]}],
    });
    let answer = call(&json!({
        "call": "render", "tree": tree,
        "options": {
            "extensions": ["carve.toc"],
            "renderers": {"carve.toc": "standard"},
        },
    }));
    let html = answer["ok"]["html"].as_str().expect("rendered HTML");
    assert!(html.starts_with("<details open>"), "{html}");
    assert_eq!(html.matches(" open").count(), 1, "{html}");
}
