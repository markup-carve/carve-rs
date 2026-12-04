//! A blank line after any block of a list item loosens the list, as in djot.js (carve-rs#5316).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn imported(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .tree;
    carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
        .output
}

#[test]
fn blank_line_after_a_block_loosens_the_list() {
    for (source, expected) in [
        (
            "- ```\n  x\n  ```\n\n  y\n- next\n",
            "- ```\n  x\n  ```\n\n  y\n\n- next\n",
        ),
        ("- > q\n\n  y\n- next\n", "- > q\n\n  y\n\n- next\n"),
        ("- # h\n\n  y\n- next\n", "- = h\n\n  y\n\n- next\n"),
        ("- | a |\n\n  y\n- next\n", "- | a |\n\n  y\n\n- next\n"),
        (
            "- ::: w\n  ::: v\n  :::\n  :::\n- n\n",
            "- :::: w\n  ::: v\n\n  :::\n  ::::\n\n  :::\n\n  :::\n\n- n\n",
        ),
        ("- a\n\n  - b\n- c\n", "- a\n  - b\n- c\n"),
        ("- a\n\n  - b\n\n  c\n- d\n", "- a\n  - b\n\n  c\n- d\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}
