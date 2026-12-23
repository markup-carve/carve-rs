//! C2-W-022, C2-W-097 (carve#8536): a no-break space at a line end is written as U+00A0, which needs no doubled backslash.
use carve::api::{Carve, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};

fn format(source: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    let codes = result.diagnostics.iter().map(|d| d.code.to_string());
    (result.source, codes.collect())
}

/// CC-8588 and its siblings.
#[test]
fn the_first_pass_is_stable() {
    for (source, expected) in [
        ("a\\\\\\ \r", "a\\\u{a0}\n"),
        ("a\\\\\\\\\\ \r", "a\\\\\\\u{a0}\n"),
        ("= a\\\\\\ \r", "= a\\\u{a0}\n"),
        ("- \\[x](u) a\\\\\\ \r", "- \\[x](u) a\\\u{a0}\n"),
    ] {
        let (written, codes) = format(source);
        assert_eq!(written, expected, "{source:?}");
        assert_eq!(codes, ["structure-unspellable", "field-unspellable"]);
        assert_eq!(format(expected), (expected.to_owned(), Vec::new()));
    }
}

#[test]
fn a_supplied_space_at_the_end_is_written_once() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[
        {"type":"text","value":"a\\"},{"type":"non_breaking_space"}]}]}"#;
    let tree = decode_tree(json, &TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(result.source, "a\\\u{a0}\n");
    assert_eq!(result.diagnostics.len(), 1);
}

#[test]
fn a_spelled_space_keeps_both_backslashes() {
    for (source, expected) in [
        ("*a\\\\\\ \r*", "*a\\\\\\ \r*\n"),
        ("a\\\\\\ b", "a\\\\\\ b\n"),
    ] {
        assert_eq!(format(source), (expected.to_owned(), Vec::new()));
    }
}
