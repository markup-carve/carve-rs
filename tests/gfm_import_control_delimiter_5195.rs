//! carve-rs#5195: U+000B and U+000C on a delimiter-shaped line are content, not table spaces (GFM, micromark).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds")
        .source
}

#[test]
fn a_form_feed_after_the_hyphens_keeps_the_paragraph() {
    assert_eq!(import("x\n---\u{c}\nz\n"), "x\n-\\--\u{c}\nz\n");
}

#[test]
fn a_vertical_tab_keeps_the_paragraph() {
    assert_eq!(import("x\n---\u{b}\nz\n"), "x\n-\\--\u{b}\nz\n");
}

#[test]
fn a_quoted_delimiter_line_keeps_the_paragraph() {
    assert_eq!(import("> x\n> ---\u{c}\n> z\n"), "> x\n> -\\--\u{c}\n> z\n");
}

#[test]
fn a_fenced_line_keeps_its_control() {
    assert_eq!(import("```\n---\u{c}\n```\n"), "```\n---\u{c}\n```\n");
}
