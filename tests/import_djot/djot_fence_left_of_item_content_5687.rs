use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn a_code_line_keeps_its_columns_past_a_fence_left_of_the_item_content() {
    assert_eq!(
        source("a) n\n\n ```\n  code\n ```\n"),
        "a) n\n\n   ```\n    code\n   ```\n"
    );
    assert_eq!(
        source("1. n\n\n ~~~\n   code\n\n ~~~\n"),
        source("1. n\n\n   ~~~\n     code\n\n   ~~~\n")
    );
    assert_eq!(
        source("10. n\n\n  ```\n   code\n"),
        source("10. n\n\n    ```\n     code\n")
    );
    assert_eq!(
        source("- [ ] n\n\n ```=html\n  <b>\n ```\n"),
        source("- [ ] n\n\n      ```=html\n       <b>\n      ```\n")
    );
}

#[test]
fn a_fence_at_the_item_content_column_strips_as_before() {
    assert_eq!(
        source("a) n\n\n   ```\n    code\n   ```\n"),
        "a) n\n\n   ```\n    code\n   ```\n"
    );
}

#[test]
fn a_fence_like_payload_line_inside_an_open_fence_caps_nothing() {
    assert_eq!(
        source("10. ```\n  ~~~\n    x\n  ~~~\n  ```\n"),
        source("10. ```\n    ~~~\n    x\n    ~~~\n    ```\n")
    );
    assert_eq!(
        source("a) n\n\n   ```\n ~~~\n    x\n ~~~\n   ```\n"),
        source("a) n\n\n   ```\n   ~~~\n    x\n   ~~~\n   ```\n")
    );
}

#[test]
fn a_fence_in_a_nested_item_closes_with_that_item() {
    assert_eq!(
        source("1. - x\n\n    ```\n ~~~\n  x\n ~~~\n"),
        ". - x\n\n    ```\n    ```\n\n  ```\n   x\n  ```\n"
    );
}
