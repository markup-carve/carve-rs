//! carve-rs#5695: a block opened on a task's marker line keeps a later line only right of its
//! marker column there, as djot.js 0.3.2 measures it.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn line_left_of_a_nested_list_marker_leaves_the_nested_list() {
    assert_eq!(
        source("- [ ] - > ```\n    code\n ```\n after\nlazy\n"),
        "- [ ] - > ```\n        > ```\n\n  code\n  `\n  after\n  lazy`\n"
    );
}

#[test]
fn fence_left_of_a_description_marker_opens_in_the_task() {
    assert_eq!(
        source("- [ ] : ```\n      ```\n  - ```\n    text\n    ```\n"),
        "- [ ] :: %%\n      : ```\n        ```\n\n  ```\n  - ```\n  text\n  ```\n"
    );
}

#[test]
fn line_at_a_description_marker_column_leaves_its_raw_block() {
    for separator in [" ", "\t"] {
        assert_eq!(
            source(&format!("- [ ] :{separator}```=html\n      a\n  tail\n")),
            "- [ ] :: %%\n      : ```=html\n\n        ```\n\n  a\n  tail\n",
            "{separator:?}"
        );
    }
}

#[test]
fn line_right_of_a_nested_list_marker_stays_in_it() {
    assert_eq!(source("- [ ] - a\n        b\n"), "- [ ] - a\n        b\n");
    assert_eq!(
        source("- [ ] - a\n\n        b\n"),
        "- [ ] - a\n\n        b\n"
    );
}
