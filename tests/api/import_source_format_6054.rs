//! carve-rs#6054, C2-A-195: the document's `carve.source` records the format
//! the caller imported; a raw HTML block inside keeps the format `html`.

use serde_json::{Value, json};

fn tree(from: &str, source: &str) -> Value {
    let reply: Value = serde_json::from_str(&carve::api::json::call(
        &json!({"call": "importDocument", "from": from, "source": source}).to_string(),
    ))
    .unwrap();
    reply["ok"]["tree"].clone()
}

#[test]
fn the_document_records_the_input_format() {
    for from in ["html", "markdown", "gfm", "djot", "bbcode"] {
        let tree = tree(from, "x");
        assert_eq!(tree["data"]["carve.source"]["format"], from, "{tree}");
        assert_eq!(
            tree["data"]["carve.source"]["locator"],
            json!({"part": "input"})
        );
    }
}

#[test]
fn a_raw_html_block_keeps_the_html_format() {
    for from in ["markdown", "gfm"] {
        let tree = tree(from, "<div>\nx\n</div>\n");
        assert_eq!(tree["data"]["carve.source"]["format"], from, "{tree}");
        assert_eq!(tree["children"][0]["format"], "html", "{tree}");
    }
}
