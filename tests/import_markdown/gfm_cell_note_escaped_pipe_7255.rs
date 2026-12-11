//! carve#7255: a table cell's note reference finds the definition that spells
//! its pipe `\|` (carve-js#6036).

use carve::api::{self, RenderOptions, json::call};
use serde_json::{Value, json};

fn gfm(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

#[test]
fn resolves_the_reproduction() {
    let source = gfm("| [^a\\|b] |\n|---|\n\n[^a\\|b]: Note.\n");
    assert_eq!(source, "|= [^a\\|b] |\n\n[^a\\|b]: Note.\n");
    let html = api::render(&source, &RenderOptions::default()).unwrap();
    assert!(html.contains("role=\"doc-noteref\""), "{html}");
    assert!(html.contains("<p>Note.<a"), "{html}");
}

#[test]
fn resolves_1000_distinct_labels() {
    for at in 0..1000 {
        let key = format!("a{at}\\|b");
        assert_eq!(
            gfm(&format!("| T[^{key}] |\n|---|\n\n[^{key}]: Note.\n")),
            format!("|= T[^{key}] |\n\n[^{key}]: Note.\n")
        );
    }
}

#[test]
fn resolves_body_cells_quotes_lists_and_repeated_calls() {
    for (input, expected) in [
        (
            "| H |\n|---|\n| [^a\\|b] |\n\n[^a\\|b]: Note.\n",
            "|= H |\n| [^a\\|b] |\n\n[^a\\|b]: Note.\n",
        ),
        (
            "> | [^a\\|b] |\n> |---|\n>\n> [^a\\|b]: Note.\n",
            "> |= [^a\\|b] |\n\n[^a\\|b]: Note.\n",
        ),
        (
            "- | [^a\\|b] |\n  |---|\n\n[^a\\|b]: Note.\n",
            "- |= [^a\\|b] |\n\n[^a\\|b]: Note.\n",
        ),
        (
            "| [^a\\|b] | [^a\\|b] |\n|---|---|\n\n[^a\\|b]: Note.\n",
            "|= [^a\\|b] |= [^a\\|b] |\n\n[^a\\|b]: Note.\n",
        ),
        (
            "| [^A\\|b] |\n|---|\n\n[^a\\|B]: Note.\n",
            "|= [^a\\|B] |\n\n[^a\\|B]: Note.\n",
        ),
    ] {
        assert_eq!(gfm(input), expected, "{input:?}");
    }
}
