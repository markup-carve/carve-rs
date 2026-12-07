use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn nested_duplicate_note_does_not_leak_its_body() {
    let imported = Carve::new()
        .import_from(
            "[^n]: :\n\n    m\n\n  [^n]: ``` x\n    c\n    ```\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[^n]: :: %%\n      : %%\n\n      m\n");
}
