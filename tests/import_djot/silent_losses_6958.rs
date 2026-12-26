//! carve-js#6958: an import reports a Djot `(1)` list marker and an empty heading.

use carve::api::{Carve, ImportFormat, ImportOptions};

const HEADING: &str = "import-structure-repaired: Empty heading dropped";

fn imported(format: ImportFormat, input: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(format))
        .unwrap();
    let losses = result
        .diagnostics
        .iter()
        .filter(|entry| entry.channel.as_str() != "import-assessment")
        .map(|entry| format!("{}: {}", entry.code.as_str(), entry.message))
        .collect();
    (result.source, losses)
}

fn marker(style: char) -> String {
    format!("import-element-mapped: Djot list delimiter ({style}) has no counterpart in Carve")
}

#[test]
fn a_parenthesized_djot_marker_is_reported_once_per_list() {
    assert_eq!(imported(ImportFormat::Djot, "(1) x\n").0, ". x\n");
    for (input, styles) in [
        ("(1) x\n(2) y\n", "1"),
        ("{data-delim=\")\"}\n(1) x\n", "1"),
        ("(a) x\n\n- b\n\n  (i) c\n", "ai"),
        ("(1) (1) a\n", "11"),
        ("(1) x\n\n(A) z\n", "1A"),
        ("(I) x\n", "I"),
        ("x[^1] y[^1]\n\n[^1]: (1) a\n", "1"),
        ("[^1]: (1) a\n\n[^1]: b\n\nx[^1]\n", ""),
        ("[^1]: b\n\n[^1]: (1) a\n\nx[^1]\n", "1"),
        ("[^1]: a\n\n    [^1]: (i) b\n\nx[^1]\n", ""),
        ("1. x\n", ""),
        ("1) x\n", ""),
        ("p\n(1) x\n", ""),
    ] {
        let expected: Vec<String> = styles.chars().map(marker).collect();
        assert_eq!(imported(ImportFormat::Djot, input).1, expected, "{input}");
    }
}

#[test]
fn an_empty_markdown_heading_is_reported() {
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        assert_eq!(imported(format, "a\n\n##\n\nb\n").0, "a\n\nb\n");
        for (input, count) in [
            ("#\n", 1),
            ("a\n\n## ##\n\nb\n", 1),
            ("- #\n- b\n", 1),
            ("> #\n", 1),
            ("#\n\n##\n", 2),
            ("# a\n", 0),
        ] {
            assert_eq!(imported(format, input).1, vec![HEADING; count], "{input}");
        }
    }
}

#[test]
fn an_empty_djot_heading_at_the_root_is_reported_as_before() {
    assert_eq!(
        imported(ImportFormat::Djot, "a\n\n#\n").1,
        ["structure-unspellable: Carve source cannot spell a heading node here"]
    );
}

#[test]
fn an_empty_html_heading_is_not_reported() {
    assert!(
        imported(ImportFormat::Html, "<p>a</p><h2></h2>")
            .1
            .is_empty()
    );
}
