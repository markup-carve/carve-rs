//! Shapes of the carve#6411 sweep that carve-rs wrote apart from carve-js: carve-rs#4645 (no escape behind a
//! content that ended early), carve#6461 (a closer repair gives no kind), carve#6462 (a strong that reads on
//! takes its braced form) and carve-rs#4646 (the probe across a link's closer). The expected bytes are carve-js's.

use carve::api::{Carve, ParseOptions, WriteOptions};

fn check(source: &str, expected: &str) {
    check_paths(source, expected, expected);
}

/// `plain` is the form written from the tree without the sidecar of the parse.
fn check_paths(source: &str, expected: &str, plain: &str) {
    let carve = Carve::new();
    let options = WriteOptions::default();
    let written = carve
        .format(source, &carve::api::FormatOptions::default())
        .unwrap();
    assert_eq!(written, expected, "{source:?}");
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    assert_eq!(carve.write(&tree, &options).unwrap(), plain, "{source:?}");
    assert_eq!(
        carve
            .format(&written, &carve::api::FormatOptions::default())
            .unwrap(),
        written
    );
}

/// fmt keeps `source`; writing its tree without the sidecar gives `plain` and no loss.
fn check_lossless(source: &str, plain: &str) {
    let carve = Carve::new();
    let written = carve
        .format(source, &carve::api::FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    let w = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(w.source, plain, "{source:?}");
    assert!(w.diagnostics.is_empty(), "{source:?}: {:?}", w.diagnostics);
    let encode = |tree: &carve::api::Tree| {
        let mut options = carve::api::EncodeOptions::default();
        options.positions = false;
        let value: serde_json::Value =
            serde_json::from_str(&carve::api::encode_tree_with(tree, options)).unwrap();
        value["children"].clone()
    };
    let read_back = carve.parse(plain, &ParseOptions::default()).unwrap();
    assert_eq!(encode(&read_back), encode(&tree), "{plain:?} reads back");
}

#[test]
fn nothing_behind_a_content_that_ended_early_asks_for_an_escape() {
    check("{*}\\*}*}|\n", "{*}\\*}*}|\n");
    check("*}\\*}*^\n", "{*}\\*}*}^\n");
    check("x(/u)\\/}/}\n", "x({/u)\\/}/}}\n");
}

#[test]
fn a_closer_repair_gives_no_kind_in_the_group_rounds() {
    // From the tree alone the repair rounds of the kind rescue read back (C2-W-088, ruling A+ on carve#7876);
    // fmt keeps the authored block.
    check_lossless("- \\{^{^^{^^}^^}^}\n", "- \\{^{^^\\{^\\^}^^}^}\n");
    // Stage B keeps the first readback-safe candidate (C2-W-088).
    check(
        "{^{^^}{,^{^[,}^}{^]\\{}[^}^}\n",
        "{^{^^}{,^\\{^\\[,}^}{^]{}\\[^}^}\n",
    );
}

#[test]
fn a_strong_that_reads_on_takes_its_braced_form() {
    check("{*{ *}[*[*]\n", "{*{ *}[*[*]\n");
}

#[test]
fn a_bare_tree_around_a_link_closer_places_no_escape() {
    // carve#6544, C2-W-088: the bare text reads back to the parsed tree,
    // so neither path places an escape for this input.
    check_paths("[*[[[^][]]]()*\n", "[*[[[^][]]]()*\n", "[*[[[^][]]]()*\n");
    check("[[*{^[ [^]]]()*\n", "[[*{^[ [^]]]()*\n");
}
