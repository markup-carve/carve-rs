//! carve#7723: C2-M-015 joins the text a cell line break leaves inside an inline element.

use carve::api::{self, ImportOptions};
use serde_json::Value;

fn tree(html: &str) -> Value {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let mut options = api::EncodeOptions::default();
    options.positions = false;
    serde_json::from_str(&api::encode_tree_with(&imported.tree, options)).unwrap()
}

fn adjacent_text(value: &Value) -> Option<String> {
    match value {
        Value::Array(items) => items
            .windows(2)
            .find(|w| w.iter().all(|v| v["type"] == "text"))
            .map(|w| format!("{w:?}"))
            .or_else(|| items.iter().find_map(adjacent_text)),
        Value::Object(map) => map.values().find_map(adjacent_text),
        _ => None,
    }
}

#[test]
fn the_three_fixture_shapes_join() {
    let cases = [
        (
            "<table><tr><td><a href=\"http://x.y\">a\nb</a></td></tr></table>",
            "a b",
        ),
        ("<table><tr><td><b>a\nb</b></td></tr></table>", "a b"),
        (
            "<table><tr><td>a<br title=\"x\">b<em>c<br class=\"z\">d</em></td></tr></table>",
            "c d",
        ),
        ("<table><tr><td><del>\nx</del></td></tr></table>", " x"),
    ];
    for (html, text) in cases {
        let doc = tree(html);
        let paragraph =
            &doc["children"][0]["children"][0]["children"][0]["children"][0]["children"][0];
        let inline = paragraph["children"].as_array().unwrap().last().unwrap();
        assert_eq!(
            inline["children"].as_array().unwrap().len(),
            1,
            "{html}: {inline}"
        );
        assert_eq!(inline["children"][0]["value"], text, "{html}");
    }
}

#[test]
fn no_cell_leaves_adjacent_text() {
    let wrappers = [
        ("<b>", "</b>"),
        ("<em>", "</em>"),
        ("<del>", "</del>"),
        ("<a href=\"u\">", "</a>"),
        ("<span class=\"k\">", "</span>"),
        ("<sup>", "</sup>"),
        ("<mark>", "</mark>"),
        ("<i>", "</i>"),
    ];
    let breaks = ["\n", "<br>", "<br class=\"z\">", "\r\n", " \n ", "\n\n"];
    let mut count = 0;
    for index in 0..1152usize {
        let (outer_open, outer_close) = wrappers[index % 8];
        let (inner_open, inner_close) = wrappers[(index / 8) % 8];
        let brk = breaks[(index / 64) % 6];
        let shape = (index / 384) % 3;
        let body = match shape {
            0 => format!("{outer_open}a{brk}b{outer_close}"),
            1 => format!("x{outer_open}{inner_open}a{brk}b{inner_close}{brk}c{outer_close}y"),
            _ => format!("{outer_open}{brk}a{inner_open}b{brk}{inner_close}{outer_close}"),
        };
        let cell = if index % 2 == 0 { "td" } else { "th" };
        let html = format!("<table><tr><{cell}>{body}</{cell}></tr></table>");
        let doc = tree(&html);
        assert_eq!(adjacent_text(&doc), None, "{html}");
        count += 1;
    }
    assert_eq!(count, 1152);
}
