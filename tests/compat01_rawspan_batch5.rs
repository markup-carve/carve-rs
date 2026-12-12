//! Complete GFM raw-span source and diagnostic pins from 0.1.14.
use carve::api::{Carve, MarkdownImportOptions};

fn check(markdown: &str, expected_source: &str) {
    let imported = Carve::new()
        .import_document(markdown, MarkdownImportOptions::default())
        .expect("import");
    assert_eq!(imported.source, expected_source);
    assert_eq!(
        serde_json::to_string(&imported.diagnostics).expect("diagnostics"),
        "[]"
    );
}

// Tagged 0.1.14 raw-span extent row 0: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_0() {
    check(
        "x <a href=\"foo  bar\"> y\n",
        "x `<a href=\"foo  bar\">`{=html} y\n",
    );
}

// Tagged 0.1.14 raw-span extent row 1: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_1() {
    check(
        "x <a href=\"foo\"> *y*\n",
        "x `<a href=\"foo\">`{=html} /y/\n",
    );
}

// Tagged 0.1.14 raw-span extent row 2: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_2() {
    check("x <a href=\"foo\">\n", "x `<a href=\"foo\">`{=html}\n");
}

// Tagged 0.1.14 raw-span extent row 3: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_3() {
    check(
        "x <a href=\"a\"> y <b> z\n",
        "x `<a href=\"a\">`{=html} y `<b>`{=html} z\n",
    );
}

// Tagged 0.1.14 raw-span extent row 4: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_4() {
    check(
        "x <a title=\"a > b\"> y\n",
        "x `<a title=\"a > b\">`{=html} y\n",
    );
}

// Tagged 0.1.14 raw-span extent row 5: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_5() {
    check(
        "x <a href=\"foo\">, y\n",
        "x `<a href=\"foo\">`{=html}, y\n",
    );
}

// Tagged 0.1.14 raw-span extent row 6: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_6() {
    check(
        "x <a href=\"u\">*y*</a> z\n",
        "x `<a href=\"u\">`{=html}/y/`</a>`{=html} z\n",
    );
}

// Tagged 0.1.14 raw-span extent row 7: exact source and empty diagnostic target.
#[test]
fn compat01_rawspan_7() {
    check(
        "x <span>y</span> z\n",
        "x `<span>`{=html}y`</span>`{=html} z\n",
    );
}
