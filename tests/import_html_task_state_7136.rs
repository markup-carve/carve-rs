//! carve#7136: a list item without a checkbox keeps `data-task-state` as a key
//! (C2-M-032, C2-M-053), ported from carve-js#5880.

use carve::api::{ImportOptions, import_document};

fn import(html: &str) -> carve::api::Imported {
    import_document(html, &ImportOptions::default()).expect("HTML import")
}

#[test]
fn plain_item_keeps_task_state() {
    let got = import(r#"<ul><li data-task-state="-">plain</li></ul>"#);
    assert_eq!(got.source, "-{data-task-state=-} plain\n");
    assert!(got.diagnostics.is_empty(), "{:?}", got.diagnostics);
}

#[test]
fn task_item_reads_task_state_into_its_mark() {
    let got = import(r#"<ul><li data-task-state="x"><input type="checkbox"> t</li></ul>"#);
    assert_eq!(got.source, "- [x] t\n");
}
