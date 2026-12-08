//! Port of the 0.1.17 HTML import caller limits (carve-js 0.1.17
//! `test/code-block-child-markup.test.ts:26` and
//! `test/code-span-child-markup.test.ts:54,59,60`), restored under the ruling
//! on carve-js#5846 and tracked in carve#7164.

use carve::api::{self, Error, ImportLimitOption, ImportOptions};
use serde_json::{Value, json};

fn import(html: &str, max_nodes: Option<usize>, max_depth: Option<usize>) -> Result<String, Error> {
    let options = {
        let mut value = ImportOptions::default();
        value.max_nodes = max_nodes;
        value.max_depth = max_depth;
        value
    };
    api::Carve::default()
        .import_document(html, &options)
        .map(|imported| imported.source)
}

fn call(source: &str, from: &str, options: &Value) -> Value {
    let request =
        json!({"call": "importDocument", "from": from, "source": source, "options": options});
    serde_json::from_str(&api::json::call(&request.to_string())).unwrap()
}

#[test]
fn refuses_an_element_nested_past_max_depth() {
    let input = "<p><code><template><b>x</b></template>word</code></p>";
    assert!(matches!(
        import(input, None, Some(3)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxDepth,
            ..
        })
    ));
    assert!(matches!(
        import(input, Some(5), None),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        })
    ));
    assert_eq!(import(input, Some(6), Some(4)).unwrap(), "`word`\n");
    assert_eq!(import(input, None, None).unwrap(), "`word`\n");
}

#[test]
fn counts_elements_only_from_the_body_top_level() {
    let spans = format!("<pre><code>{}</code></pre>", "<span>x</span>".repeat(10));
    assert!(matches!(
        import(&spans, Some(10), None),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        })
    ));
    assert!(matches!(
        import(&spans, None, Some(2)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxDepth,
            ..
        })
    ));
    assert_eq!(import(&spans, None, Some(3)), import(&spans, None, None));
    let full =
        "<!doctype html><html><head><title>t</title></head><body><p>a<b>b</b></p></body></html>";
    assert!(matches!(
        import(full, None, Some(1)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxDepth,
            ..
        })
    ));
    assert_eq!(import(full, None, Some(2)), import(full, None, None));
    assert_eq!(import("text only", None, Some(0)).unwrap(), "text only\n");
}

#[test]
fn caller_depth_runs_before_the_engine_depth_guard() {
    let deep = format!("{}x{}", "<div>".repeat(1000), "</div>".repeat(1000));
    assert!(matches!(
        import(&deep, None, Some(1)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxDepth,
            ..
        })
    ));
}

#[test]
fn the_first_budget_the_carve_js_walk_meets_wins() {
    let full = "<!doctype html><html><body><blockquote><code><b><blockquote>x";
    assert!(matches!(
        import(full, Some(4), Some(0)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxDepth,
            ..
        })
    ));
    assert!(matches!(
        import("<p>a</p><p>b</p>", Some(1), Some(5)),
        Err(Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        })
    ));
}

#[test]
fn json_boundary_names_the_limit() {
    let input = "<p><code><template><b>x</b></template>word</code></p>";
    let answer = call(input, "html", &json!({"maxDepth": 3}));
    assert_eq!(answer["error"]["name"], "ImportLimitError");
    assert_eq!(answer["error"]["option"], "maxDepth");
    assert_eq!(answer["error"]["limit"], 3);
    assert_eq!(
        answer["error"]["message"],
        "HTML import depth limit exceeded"
    );
    let answer = call(input, "html", &json!({"maxNodes": 5}));
    assert_eq!(answer["error"]["option"], "maxNodes");
    assert_eq!(answer["error"]["limit"], 5);
    let answer = call(input, "html", &json!({"maxNodes": 6, "maxDepth": 4}));
    assert_eq!(answer["ok"]["source"], "`word`\n");
}

#[test]
fn json_boundary_refuses_a_bad_max_depth() {
    for value in [json!(-1), json!(1.5), json!("3"), Value::Null] {
        let answer = call("<p>x</p>", "html", &json!({"maxDepth": value}));
        assert_eq!(answer["error"]["name"], "CarveOptionError", "{value}");
    }
    let answer = call("x", "gfm", &json!({"maxDepth": 3}));
    assert_eq!(answer["error"]["message"], "option maxDepth: HTML only");
}
