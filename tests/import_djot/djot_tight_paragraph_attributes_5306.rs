//! Attributes of a tight list item's paragraph survive the Djot import (carve-rs#5306).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn check(source: &str, expected: &str) {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let written = carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .unwrap()
        .output;
    assert_eq!(written, expected, "{source:?}");
    assert!(imported.diagnostics.is_empty(), "{source:?}");
}

#[test]
fn marker_line_attributes_stay_on_the_paragraph() {
    check("- {.a}\n  p\n", "- {.a}\n  p\n");
    check("1. {.a}\n   p\n", ". {.a}\n  p\n");
    check("- {% c %}\n  {#j}\n  p\n", "- {#j}\n  p\n");
    check("- {.a}\n  p\n- n\n", "- {.a}\n  p\n- n\n");
    check("- [ ] {.a}\n  p\n", "- [ ] {.a}\n  p\n");
}

#[test]
fn an_attribute_line_after_a_nested_list_is_kept() {
    check(
        "- a\n\n  - li\n\n  {.c}\n  para\n",
        "- a\n  - li\n\n  {.c}\n  para\n",
    );
}

#[test]
fn attributes_do_not_change_the_list_spacing() {
    check("- # h\n  {.c}\n  p\n- n\n", "- = h\n\n  {.c}\n  p\n- n\n");
    check("- {% c %}\n  p\n- n\n", "- p\n- n\n");
}

#[test]
fn a_tight_item_in_a_note_keeps_its_attributes() {
    check(
        "b[^n]\n\n[^n]: x\n\n  - {.a}\n    p\n",
        "b[^n]\n\n[^n]: x\n\n  - {.a}\n    p\n",
    );
}
