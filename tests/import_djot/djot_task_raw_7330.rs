use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn task_box_raw_payload_excludes_container_padding() {
    let input = "- [ ] : ``` =html\n        <b>x</b>\n        ```\n\n        p\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        result.source,
        "- [ ] :: %%\n      : ```=html\n        <b>x</b>\n        ```\n\n        p\n"
    );
}

#[test]
fn direct_task_raw_payload_excludes_container_padding() {
    let input = "- [ ] ``` =html\n      <b>x</b>\n      ```\n\n      p\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(result.source, "- [ ] ```=html\n  <b>x</b>\n  ```\n\n  p\n");
}

#[test]
fn direct_task_code_payload_excludes_container_padding() {
    let input = "- [ ] ```\n      x\n      ```\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(result.source, "- [ ] ```\n  x\n  ```\n");
}
