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
fn nested_task_div_closers_belong_to_their_items() {
    assert_eq!(
        source("- [ ] :::x\n  :::\n  - [ ] :::y\n    :::\nafter\n"),
        "- [ ] ::: x\n\n  :::\n\n  - [ ] ::: y\n\n    :::\n\nafter\n"
    );
    assert_eq!(
        source("- [x] :::x\n  :::\n  - [X] :::y\n    :::\nafter\n"),
        "- [x] ::: x\n\n  :::\n\n  - [x] ::: y\n\n    :::\n\nafter\n"
    );
    assert_eq!(
        source("  - [ ] :::x\n    :::\n    - [x] :::y\n      :::\nafter\n"),
        "- [ ] ::: x\n\n  :::\n\n  - [x] ::: y\n\n    :::\n\nafter\n"
    );
    assert_eq!(
        source("  - [ ] ```\n    x\n    ```\n"),
        "- [ ] ```\n  x\n  ```\n"
    );
}
