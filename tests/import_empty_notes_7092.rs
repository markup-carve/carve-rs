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
    assert_eq!(got["source"], "[^a]\n[^b]\n\n[^a]: %%\n\n[^b]: %%\n");
}

#[test]
fn thousand_empty_notes_keep_a_spellable_body() {
    for n in 0..1000 {
        let key = format!("note{n}");
        let input = match n % 4 {
            0 => format!("[^{key}]\n\n[^{key}]:\n"),
            1 => format!("before [^{key}]\n\n[^{key}]:\n"),
            2 => format!("[^{key}]\n"),
            _ => format!("[^{key}]\n\nafter\n"),
        };
        let got = imported("djot", &input);
        assert!(
            got["source"]
                .as_str()
                .unwrap_or("")
                .contains(&format!("[^{key}]: %%")),
            "{input:?}: {got}"
        );
    }
}
