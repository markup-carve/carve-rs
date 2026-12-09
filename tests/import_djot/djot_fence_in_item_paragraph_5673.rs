//! A fence line that goes on in a list item's paragraph is paragraph text, as in djot.js
//! (carve-rs#5673): it opens no code block, so a later lazy line stays in the item.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn a_fence_line_in_the_item_paragraph_stays_text() {
    assert_eq!(
        source("- n\n ```\ncode\n```\n"),
        "- n\n  `\n  code`\n\n```\n```\n"
    );
}

#[test]
fn a_fence_line_after_a_blank_line_still_opens_a_code_block() {
    assert_eq!(
        source("- n\n\n  ```\n  code\n  ```\n"),
        "- n\n\n  ```\n  code\n  ```\n"
    );
}
