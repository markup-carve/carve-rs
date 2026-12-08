use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn nested_duplicate_note_does_not_leak_its_body() {
    let imported = Carve::new()
        .import_document(
            "[^n]: :\n\n    m\n\n  [^n]: ``` x\n    c\n    ```\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[^n]: :: %%\n      : %%\n\n      m\n");
}
