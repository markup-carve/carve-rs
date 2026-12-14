use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn heading_after_attribute_line_exits_nested_task_list() {
    let input = "- [x] - b\n  - {.c}\n    # h\n";
    let source = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source;
    assert_eq!(source, "- [x] - b\n  - %%\n\n  = h\n");
    let input = "- [x] - b\n  - c\n    # h\n";
    let source = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source;
    assert_eq!(source, "- [x] - b\n  - c\n\n  = h\n");
}
