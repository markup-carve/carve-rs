//! carve-rs#5188: every block kind the reader counts toward C2-B-190 counts on import too (C2-M-006).

use carve::api::{self, ImportOptions};

// A bare `<figure>` around one figure collapses into it (carve#7300, C2-M-043), so
// each level holds a second block to keep the tree deep.
fn nested(open: &str, close: &str, levels: usize) -> String {
    format!("{}x{}", open.repeat(levels), close.repeat(levels))
}

#[test]
fn figures_beyond_the_block_cap_are_refused() {
    let err = api::import_document(
        &nested("<figure><p>a</p>", "</figure>", 201),
        &ImportOptions::default(),
    )
    .unwrap_err();
    assert_eq!(err.category(), "import-input-invalid");
}

#[test]
fn admonitions_beyond_the_block_cap_are_refused() {
    let err = api::import_document(
        &nested("<aside class=\"admonition note\">", "</aside>", 201),
        &ImportOptions::default(),
    )
    .unwrap_err();
    assert_eq!(err.category(), "import-input-invalid");
}

#[test]
fn raw_html_figures_beyond_the_block_cap_are_refused() {
    let options = {
        let mut value = ImportOptions::default();
        value.raw_html = true;
        value
    };
    let err =
        api::import_document(&nested("<figure><p>a</p>", "</figure>", 201), &options).unwrap_err();
    assert_eq!(err.category(), "import-input-invalid");
}
