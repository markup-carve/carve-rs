use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn wrapped_attribute_after_task_code_block_attaches_to_following_paragraph() {
    let imported = Carve::new()
        .import_document(
            "- [ ] ```\n  x\n  ```\n\n  {.a\n   k=v}\n  p\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "- [ ] ```\n  x\n  ```\n\n  {.a k=v}\n  p\n"
    );
}
