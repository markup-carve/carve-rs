//! Ports carve-js 0.1.17 `test/nested-footnote-lint-sites.test.ts`.

use carve::lint::{LintOptions, lint};

fn findings(source: &str, code: &str) -> Vec<carve::diagnostic::Diagnostic> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == code)
        .collect()
}

#[test]
fn unused_duplicate_footnote_reports_only_first_definition() {
    let source = "- a\n\n[^f]: t\n[^f]: a\n[^f]: b\n";
    let found: Vec<_> = lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| {
            matches!(
                finding.code,
                "unused-footnote-definition" | "duplicate-footnote-definition"
            )
        })
        .map(|finding| (finding.code, finding.pos.expect("position").start_offset))
        .collect();
    assert_eq!(
        found,
        [
            ("unused-footnote-definition", 5),
            ("duplicate-footnote-definition", 13),
            ("duplicate-footnote-definition", 21)
        ]
    );
}

#[test]
fn used_duplicate_footnote_has_no_unused_finding() {
    let source = "See [^f].\n\n[^f]: first\n[^f]: duplicate\n";
    assert!(findings(source, "unused-footnote-definition").is_empty());
    assert_eq!(findings(source, "duplicate-footnote-definition").len(), 1);
}
