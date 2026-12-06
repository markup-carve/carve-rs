//! carve#7446, C2-M-119: the copies of inline elements in an imported stanza draw on one budget.
//! Port of carve-js#6137.
use carve::api::json;
use serde_json::{Value, json};

const REPAIRED: &[&str] = &["import-structure-repaired"];

fn stanza(html: &str) -> String {
    format!("<div class=\"line-block\" data-carve-line-block=\"\"><p>{html}</p></div>")
}

/// The reply to an import of `source`, its copy budget lowered to `budget` bytes.
fn call(from: &str, source: &str, budget: Option<usize>, options: &Value) -> Value {
    let mut request = json!({
        "call": "importDocument", "from": from, "source": source, "options": options,
    });
    if let Some(budget) = budget {
        request["host"] = json!({ "limits": { "derivedTextBytes": budget } });
    }
    serde_json::from_str(&json::call(&request.to_string())).expect("a JSON reply")
}

fn import(html: &str, budget: Option<usize>) -> (String, Vec<String>) {
    let reply = call("html", html, budget, &json!({}));
    let got = &reply["ok"];
    let entries = got["diagnostics"].as_array().expect("diagnostics");
    let text = |v: &Value| v.as_str().expect("text").to_string();
    let codes = entries.iter().map(|e| text(&e["code"])).collect();
    (text(&got["source"]), codes)
}

/// A later copy of `<em title="T">` costs 32 + 8 (`emphasis`) + 5 (`title`) + 1 = 46 bytes.
#[test]
fn a_long_attribute_over_many_lines_stays_bounded() {
    let lines = format!("{}b", "a\n".repeat(4000));
    let long = "x".repeat(8000);
    for (open, close) in [
        (format!("<em title=\"{long}\">"), "</em>"),
        (format!("<a href=\"/{long}\">"), "</a>"),
    ] {
        let (source, codes) = import(&stanza(&format!("{open}{lines}{close}")), None);
        assert!(source.len() < 1_100_000);
        assert_eq!(codes, REPAIRED);
    }
}

/// The budget follows the text the caller imports, also where it is another format.
#[test]
fn another_format_has_the_budget_of_its_text() {
    let source = "{data-carve-line-block=\"\"}\n::: line-block\n_a\nb_\n:::\n";
    let read = |budget| call("djot", source, Some(budget), &json!({}))["ok"]["source"].clone();
    assert_eq!(read(40), "::: |\n/a/\n/b/\n:::\n");
    assert_eq!(read(39), "::: |\n/a/\nb\n:::\n");
}
