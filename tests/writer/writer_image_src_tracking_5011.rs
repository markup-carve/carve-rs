//! Writer diagnostics for images reached through repeated and nested groups.

use carve::api::{self, ImportOptions, WriteOptions};

#[test]
fn missing_image_sources_survive_repeated_and_nested_writes() {
    let html = "<p><img alt=A></p><p><img alt=A></p>\
        <ul><li><img alt=A></li></ul>\
        <table><tr><td><img alt=A></td></tr></table>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let written = api::Carve::new()
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .unwrap();
    let missing: Vec<_> = written
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "image-src-unknown")
        .collect();
    assert_eq!(missing.len(), 4, "{:?}", written.diagnostics);
    assert_eq!(
        written.source.matches("![A]()").count(),
        4,
        "{}",
        written.source
    );
    assert!(missing.iter().all(|entry| entry.path.is_some()));
}
