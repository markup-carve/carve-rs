use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import succeeds")
        .source
}

#[test]
fn nested_same_label_note_keeps_its_text() {
    assert_eq!(imported("[^n]\n\n[^n]: [^n]: x\n"), "[^n]\n\n[^n]: x\n");
    assert_eq!(imported("- [^n]: [^n]: x\n"), "- %%\n\n[^n]: x\n");
}

#[test]
fn repeated_marker_depth_and_label_case_keep_the_body() {
    assert_eq!(imported("[^N]\n\n[^n]: [^N]: *x*\n"), "[^n]\n\n[^n]: /x/\n");
    assert_eq!(
        imported("[^n]\n\n[^n]: [^n]: [^n]: x\n"),
        "[^n]\n\n[^n]: x\n"
    );
}

#[test]
fn another_nested_label_still_has_its_own_definition() {
    assert_eq!(
        imported("[^n]\n\n[^n]: [^m]: x\n"),
        "[^n]\n\n[^n]: {%%}\n\n[^m]: x\n"
    );
}

#[test]
fn repeated_marker_keeps_continuation_blocks() {
    let paragraph = imported("[^n]\n\n[^n]: [^n]: x\n\n    more\n");
    assert_eq!(paragraph, "[^n]\n\n[^n]: x\n\n  more\n");

    let list = imported("[^n]\n\n[^n]: [^n]: - a\n    - b\n");
    assert_eq!(list, "[^n]\n\n[^n]: - a\n  - b\n");

    let fenced = imported("[^n]\n\n[^n]: [^n]: ```\n    c\n    ```\n");
    assert_eq!(fenced, "[^n]\n\n[^n]: ```\n  c\n  ```\n");
}

#[test]
fn spaced_link_reference_label_is_not_a_nested_note() {
    assert_eq!(
        imported("[^n]\n\n[^n]: [^ n ]: /url\n\n[link][^ n ]\n"),
        "[^n]\n\n[link](/url)\n\n[^n]: {%%}\n"
    );
}
