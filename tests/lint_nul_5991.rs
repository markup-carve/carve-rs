//! C2-B-218 and C2-W-138: lint ranges count the original bytes.

use carve::api::{ByteRange, LintOptions, lint, prepare_lint};

#[test]
fn nul_does_not_indent_the_next_block() {
    for source in [
        "a\0b\n***\n",
        "é\0\0b\r\n\r\n= heading\n",
        "a\0\n\n- item\n",
    ] {
        let options = LintOptions::default();
        let direct = lint(source, &options).expect("lint");
        assert!(direct.diagnostics.is_empty(), "{source:?}: {direct:?}");
        let prepared = prepare_lint(source, &options).expect("prepare");
        assert!(prepared.lint().diagnostics.is_empty());
    }
}

#[test]
fn lint_ranges_on_both_sides_of_replacements() {
    let source = "[a\0b][ref]\n\n\0é\u{2066}\n";
    let result = lint(source.as_bytes(), &LintOptions::default()).expect("lint bytes");
    let range = |code: &str| {
        result
            .diagnostics
            .iter()
            .find(|d| d.code.as_str() == code)
            .and_then(|d| d.range)
    };
    assert_eq!(
        range("unresolved-reference-link"),
        Some(ByteRange::new(0, 10))
    );
    assert_eq!(
        range("bidi-control-in-source"),
        Some(ByteRange::new(15, 18))
    );
}
