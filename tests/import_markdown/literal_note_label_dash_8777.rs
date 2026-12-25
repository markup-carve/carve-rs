//! carve#8777, C2-W-088 and C2-W-091: import escapes a block opener behind an escaped footnote label.

use carve::api::json::call;
use serde_json::{Value, json};

fn source_of(request: &Value) -> String {
    let response: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    response["ok"]["source"]
        .as_str()
        .unwrap_or_else(|| panic!("{request}: {response}"))
        .to_string()
}

#[test]
fn import_writes_the_escapes_that_fmt_writes() {
    for (from, input, expected) in [
        ("markdown", "[^x]: - text\n", "\\[^x]: \\- text\n"),
        ("gfm", "\\[^x]: - text\n", "\\[^x]: \\- text\n"),
        ("djot", "\\[^x]: - text\n", "\\[^x]: \\- text\n"),
    ] {
        let imported = source_of(&json!({"call": "importDocument", "from": from, "source": input}));
        assert_eq!(imported, expected, "{from}: {input:?}");
        let formatted = source_of(&json!({"call": "format", "source": imported}));
        assert_eq!(formatted, imported, "{from}: {input:?}");
    }
}
