//! Port of carve-js 0.1 `a-djot-table-caption-and-an-empty-note-body-survive-import.test.ts`.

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
fn empty_djot_footnotes_get_comment_bodies() {
    let got = imported("djot", "[^a]\n[^b]\n\n[^b]:\n");
    assert_eq!(got["source"], "[^1]\n[^2]\n\n[^1]: %%\n\n[^2]: %%\n");
}

#[test]
fn five_hundred_empty_notes_keep_a_spellable_body() {
    for n in 0..500 {
        let key = format!("note{n}");
        let input = match n % 4 {
            0 => format!("[^{}]\n\n[^{}]:\n", key, key),
            1 => format!("before [^{}]\n\n[^{}]:\n", key, key),
            2 => format!("[^{}]\n", key),
            _ => format!("[^{}]\n\nafter\n", key),
        };
        let got = imported("djot", &input);
        assert!(
            got["source"].as_str().unwrap_or("").contains("[^1]: %%"),
            "{input:?}: {got}"
        );
    }
}
