use carve::api::json;
use serde_json::{Value, json};

fn call(request: Value) -> Value {
    serde_json::from_str(&json::call(&request.to_string())).unwrap()
}

#[test]
fn list_table_keeps_authored_style_before_generated_alignment() {
    let answer = call(json!({
        "call": "render",
        "source": "{aligns=\"center\"}\n::: list-table\n- -{style=\"color:red\"} A\n  - B\n:::\n",
        "options": {
            "extensions": ["carve.listTable"],
            "renderers": {"carve.listTable": "standard"},
        },
    }));
    let html = answer["ok"]["html"].as_str().unwrap();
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
        let answer = call(json!({
            "call": "render", "source": source,
            "options": {"idPrefix": "p-", "extensions": [extension], "renderers": {extension: "standard"}},
        }));
        let html = answer["ok"]["html"].as_str().unwrap();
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
    let parsed = call(json!({
        "call": "parse", "source": "::: details \"A\"\nBody.\n:::\n",
        "options": {"extensions": ["carve.details"]},
    }));
    let mut tree = parsed["ok"]["tree"].clone();
    tree["children"][0]["attrs"] = json!({"classes": ["javascript:x", "safe"]});
    let answer = call(json!({"call": "render", "tree": tree, "options": options}));
    let html = answer["ok"]["html"].as_str().unwrap();
    assert!(html.contains("class=\"safe\""), "{html}");
    assert!(!html.contains("javascript:x"), "{html}");
}
