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

#[test]
fn a_lazy_line_after_a_closed_fence_and_a_paragraph_stays_in_the_item() {
    assert_eq!(
        source("- n\n\n  ```\n  code\n  ```\n  after\nlazy\n"),
        "- n\n\n  ```\n  code\n  ```\n\n  after\n  lazy\n"
    );
}

#[test]
fn a_nested_fences_closer_opens_nothing_in_the_item() {
    assert_eq!(
        source("- : ```\n      code\n      ```\n  p\nlazy\n"),
        "- :: %%\n  : ```\n      code\n    ```\n\n  p\n  lazy\n"
    );
}

#[test]
fn a_fence_line_that_leaves_the_nested_item_opens_a_fence_in_the_outer_item() {
    assert_eq!(
        source("- [ ] : ```\n        code\n      ```\n  p\nlazy\n"),
        "- [ ] :: %%\n      : ```\n        code\n        ```\n\n  ```\n  p\n  ```\n\nlazy\n"
    );
}

#[test]
fn a_lazy_line_after_a_quoted_fence_stays_in_the_item() {
    let input = "- > ```\n  > code\n  > ```\n  after\nlazy\n";
    assert!(
        source(input).ends_with("  after\n  lazy\n"),
        "{:?}",
        source(input)
    );
}

#[test]
fn a_line_that_drops_a_quote_marker_or_a_nested_column_ends_the_quoted_fence() {
    for (input, expected) in [
        (
            "- > ```\n  >foo\nlazy\n",
            "- > ```\n  > ```\n\n  >foo\n  lazy\n",
        ),
        (
            "- : > ```\n  > foo\nlazy\n",
            "- :: %%\n  : > ```\n    > ```\n\n  > foo\n  > lazy\n",
        ),
        (
            "- - > ~~~\n    code\n  ~~~\n  after\nlazy\n",
            "- - > ```\n    > ```\n\n    code\n\n  ```\n  after\n  ```\n\nlazy\n",
        ),
    ] {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn a_second_nested_fence_stays_in_its_container() {
    assert_eq!(
        source("- [ ] : ```\n        ```\n        ```\n  p\nlazy\n"),
        "- [ ] :: %%\n      : ```\n        ```\n\n        ```\n        ```\n\n  p\n  lazy\n"
    );
}

#[test]
fn a_quoted_first_fence_keeps_a_later_description_fence_body() {
    for (input, expected) in [
        (
            "- [ ] > ```\n  > ```\n  : ```\n    code\n",
            "- [ ] > ```\n  > ```\n\n  :: %%\n  : ```\n    code\n    ```\n",
        ),
        (
            "- [ ] > ```\n      > ```\n  : ```\n      code\n",
            "- [ ] > ```\n  > ```\n\n  :: %%\n  : ```\n      code\n    ```\n",
        ),
    ] {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn the_task_fence_strip_ends_with_the_nested_fence() {
    assert_eq!(
        source("- [ ] : ```\n        ```\n  - ```\n    text\n    ```\n"),
        "- [ ] :: %%\n      : ```\n        ```\n\n  - ```\n    text\n    ```\n"
    );
}
