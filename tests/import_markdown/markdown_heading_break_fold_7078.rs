//! Markdown heading export folds tree line breaks to one space and keeps authored
//! spaces and tabs, as the released 0.1 writer did (CARVE-P11-044, carve#7078).

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn md_with_text(level: usize, value: &str) -> String {
    let parsed = api::parse(
        &format!("{} placeholder\n", "=".repeat(level)),
        &ParseOptions::default(),
    )
    .unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["children"][0]["children"][0]["value"] = json!(value);
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

// A lone CR is dropped as text before the heading is written, as in carve-js.
#[test]
fn an_embedded_line_break_stays_on_the_heading_line() {
    for value in ["a\n# b", "a\r\n# b", "a\n\n# b", "a\n\r\n# b"] {
        assert_eq!(md_with_text(1, value), "# a # b\n", "{value:?}");
    }
}

#[test]
fn spaces_and_tabs_around_a_break_are_kept() {
    let mut variants = 0;
    for level in 1..=6 {
        for gap in ["", " ", "\t", "  ", " \t", "\t\t"] {
            for line_break in ["\n", "\r\n", "\n\n"] {
                for follower in ["#", "##", ">", "-", "1.", "|", "="] {
                    let value = format!("a{gap}{line_break}{follower}{gap}b");
                    let expected = format!("{} a{gap} {follower}{gap}b\n", "#".repeat(level));
                    assert_eq!(md_with_text(level, &value), expected, "{value:?}");
                    variants += 1;
                }
            }
        }
    }
    assert_eq!(variants, 756);
}

// Port of the released 0.1.14 behavior for interior gaps, as in `= a\tb  c\t##`.
#[test]
fn interior_spaces_and_tabs_are_not_collapsed() {
    let tree = api::parse("= a\tb  c\t##\n", &ParseOptions::default()).unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert_eq!(output, "# a\tb  c\t\\##\n");
}
