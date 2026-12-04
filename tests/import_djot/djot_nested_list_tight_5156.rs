use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_blank_after_a_nested_list_keeps_the_outer_list_tight() {
    assert_eq!(
        source("- a\n- one\n\n  - two\n\n  para\n  more\n"),
        "- a\n- one\n  - two\n\n  para\n  more\n"
    );
    assert_eq!(source("- a\n\n- b\n"), "- a\n\n- b\n");
    assert_eq!(source("- a\n\n  b\n"), "- a\n\n  b\n");
    assert_eq!(source("- a\n\n  > q\n"), "- a\n\n  > q\n");
    assert_eq!(
        source("- a\n\n  ```\n  x\n  ```\n"),
        "- a\n\n  ```\n  x\n  ```\n"
    );
}
