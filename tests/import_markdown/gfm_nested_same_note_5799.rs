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
