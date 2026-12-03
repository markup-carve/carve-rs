//! carve#7386: an escaped-pipe note call in a GFM table cell resolves to its
//! definition in every container and after paragraph-ending lines. Expected
//! values are carve-js 13d6b04b (`gfm-table-labels-7386.test.ts`).

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

const CASES: &[(&str, &str)] = &[
    (
        "[^a|b]: Note.\n\n> | T[^a\\|b] |\n> |---|\n",
        "> |= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    (
        "[^a|b]: Note.\n\n- | T[^a\\|b] |\n  |---|\n",
        "- |= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    (
        "[^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n",
        "|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    (
        "Para[^a|b]\n[^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n",
        "Para[^a%7Cb]\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    (
        "> P[^a|b]\n> [^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n",
        "> P[^a%7Cb]\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    (
        "---\n[^a|b]: Note.\n\n| [^a\\|b] |\n|---|\n",
        "***\n\n|= [^a%7Cb] |\n\n[^a%7Cb]: Note.\n",
    ),
    // An indented line that continues a paragraph is no definition.
    (
        "Para\n    [^a|b]: fake\n\n| T[^a\\|b] |\n|---|\n\n[^a\\|b]: Real\n",
        "Para\n\\[^a|b]: fake\n\n|= T[^a\\|b] |\n\n[^a\\|b]: Real\n",
    ),
];

#[test]
fn escaped_pipe_cell_calls_meet_their_definition() {
    for (source, expected) in CASES {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}
