//! carve#7404: Markdown and ANSI export keep the task box of an ordered list item, as for a bullet item.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn tree(source: &str) -> api::Tree {
    api::parse(source, &ParseOptions::default()).unwrap()
}

fn md(source: &str) -> String {
    export::to_markdown(&tree(source), &ExportOptions::default())
        .unwrap()
        .output
}

fn ansi(source: &str) -> String {
    let options = {
        let mut value = ExportOptions::default();
        value.use_colors = Some(false);
        value
    };
    export::to_ansi(&tree(source), &options).unwrap().output
}

#[test]
fn writes_the_ticket_input_in_markdown() {
    assert_eq!(
        md("1. [x] a\n2. [ ] b\n\n- [x] c\n"),
        "1. [x] a\n2. [ ] b\n\n- [x] c\n"
    );
}

#[test]
fn writes_ordered_task_variants_in_markdown() {
    for (source, expected) in [
        ("3) [X] a\n4) [ ] b\n", "3) [x] a\n4) [ ] b\n"),
        (
            "1. [x] a\n\n   more\n2. [ ] b\n",
            "1. [x] a\n\n   more\n2. [ ] b\n",
        ),
        ("- [ ] a\n  1. [x] n\n", "- [ ] a\n  1. [x] n\n"),
        ("1. [x] a\n   - [ ] n\n", "1. [x] a\n   - [ ] n\n"),
        ("> 1. [x] a\n", "> 1. [x] a\n"),
        ("1. a\n2. b\n", "1. a\n2. b\n"),
    ] {
        assert_eq!(md(source), expected, "{source:?}");
    }
}

#[test]
fn reports_no_loss_for_the_box() {
    let written = export::to_markdown(&tree("1. [x] a\n"), &ExportOptions::default()).unwrap();
    assert!(written.diagnostics.is_empty());
}

#[test]
fn draws_the_box_after_the_number_in_ansi() {
    assert_eq!(ansi("1. [x] a\n2. [ ] b\n"), "1. ☑ a\n2. ☐ b\n");
    assert_eq!(ansi("1. a\n"), "1. a\n");
}

#[test]
fn leaves_plain_text_as_for_a_bullet_task() {
    let written =
        export::to_plain_text(&tree("1. [x] a\n\n- [x] c\n"), &ExportOptions::default()).unwrap();
    assert_eq!(written.output, "1. a\n\n- c\n");
}
