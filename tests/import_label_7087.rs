//! Port of carve-js 0.1 `a-container-label-keeps-tabs-on-html-import.test.ts`.

use carve::api::json::call;
use serde_json::{Value, json};

fn imported(from: &str, source: &str) -> Value {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": from, "source": source}).to_string(),
    ))
    .unwrap();
    result
        .get("ok")
        .cloned()
        .unwrap_or_else(|| panic!("{source:?}: {result}"))
}

#[test]
fn representable_html_div_label_survives() {
    let got = imported(
        "html",
        "<div><p class=\"div-label\">a  b\nc</p><p>body</p></div>",
    );
    assert_eq!(got["source"], "::: [a b c]\nbody\n:::\n");
}

#[test]
fn five_hundred_div_labels_fold_only_representable_whitespace() {
    for n in 0..500 {
        let label = format!("label{n}");
        let gap = ["  ", "\n", "\r\n", " \n  ", " \r\t"][n % 5];
        let inner =
            format!("<div><p class=\"div-label\">{label}{gap}value</p><p>body{n}</p></div>");
        let html = match n % 4 {
            0 => inner,
            1 => format!("<p>before</p>{inner}<p>after</p>"),
            2 => format!("<blockquote>{inner}</blockquote>"),
            _ => format!("<section>{inner}</section>"),
        };
        let got = imported("html", &html);
        assert!(
            got["source"]
                .as_str()
                .unwrap_or("")
                .contains(&format!("[{label} value]")),
            "{html}: {got}"
        );
    }
}
