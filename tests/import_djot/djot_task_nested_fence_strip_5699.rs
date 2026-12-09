//! carve-rs#5699: a fence that opens and closes inside a container on a task's later line keeps
//! the task's narrow strip, so its text keeps the columns djot.js 0.3.2 reads.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn raw_block_in_a_later_description_keeps_its_padding() {
    assert_eq!(
        source("- [ ] task\n\n  : ``` =html\n      <b>x</b>\n      ```\n"),
        "- [ ] task\n\n  :: %%\n  : ```=html\n      <b>x</b>\n    ```\n"
    );
}

#[test]
fn code_block_in_a_later_description_keeps_its_padding() {
    assert_eq!(
        source("- [ ] task\n\n  : ```\n      x\n      ```\n"),
        "- [ ] task\n\n  :: %%\n  : ```\n      x\n    ```\n"
    );
}
