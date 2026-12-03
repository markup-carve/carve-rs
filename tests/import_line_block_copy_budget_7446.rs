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

fn check(html: &str, budget: usize, body: &str, codes: &[&str]) {
    let (source, found) = import(&stanza(html), Some(budget));
    assert_eq!(source, format!("::: |\n{body}\n:::\n"), "{html} {budget}");
    assert_eq!(found, codes, "{html} {budget}");
}

/// A later copy of `<em title="T">` costs 32 + 8 (`emphasis`) + 5 (`title`) + 1 = 46 bytes.
#[test]
fn a_later_copy_draws_its_cost() {
    for (budget, body, codes) in [
        (92, "/a/{title=T}\n/b/{title=T}\n/c/{title=T}", &[][..]),
        (91, "/a/{title=T}\n/b/{title=T}\nc", REPAIRED),
        (46, "/a/{title=T}\n/b/{title=T}\nc", REPAIRED),
        (45, "/a/{title=T}\nb\nc", REPAIRED),
        (0, "/a/{title=T}\nb\nc", REPAIRED),
    ] {
        check("<em title=\"T\">a\nb<br>c</em>", budget, body, codes);
        let with_id = body.replacen('{', "{#long-identifier ", 1);
        let html = "<em id=\"long-identifier\" title=\"T\">a\nb<br>c</em>";
        check(html, budget, &with_id, codes);
    }
}

#[test]
fn copies_draw_in_line_order_and_from_the_inside_out() {
    let nested = "<em><strong>a\nb</strong></em>";
    check(nested, 40, "/*a*/\n*b*", REPAIRED);
    let smaller = "<em title=\"long\">a\nb</em>\n<em>c\nd</em>";
    check(smaller, 40, "/a/{title=long}\nb\n/c/\n/d/", REPAIRED);
    check(
        "<a href=\"/u\">a\nb <em>c</em></a>",
        0,
        "[a](/u)\nb /c/",
        REPAIRED,
    );
}

#[test]
fn the_stanzas_of_an_import_share_one_budget() {
    let html = stanza("<em>a\nb</em>") + &stanza("<em>c\nd\ne</em>");
    let (source, codes) = import(&html, Some(40));
    assert_eq!(source, "::: |\n/a/\n/b/\n:::\n\n::: |\n/c/\nd\ne\n:::\n");
    assert_eq!(codes, REPAIRED);
}

#[test]
fn a_copy_that_is_not_made_is_no_node() {
    let html = stanza(&format!("<em>{}b</em>", "a\n".repeat(50)));
    let run = |budget| call("html", &html, budget, &json!({ "maxNodes": 20 }));
    assert!(run(None).get("error").is_some());
    assert!(run(Some(0)).get("ok").is_some());
}

#[test]
fn the_ranged_comment_scan_draws_on_a_budget_of_its_own() {
    let comment = "<p>x<span class=\"comment-start\" data-comment-id=\"1\">n</span>y<span class=\"comment-end\" data-comment-id=\"1\"></span></p>";
    let html = stanza("<em>a\nb</em>") + comment;
    let (source, _) = import(&html, Some(40));
    assert!(source.starts_with("::: |\n/a/\n/b/\n:::\n"), "{source}");
}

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
