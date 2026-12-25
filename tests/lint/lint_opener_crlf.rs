//! C2-B-010, C2-B-127: a physical line ending is not part of an opener.

use carve::lint::{LintOptions, lint};

#[test]
fn nested_figures_have_the_same_findings_across_line_endings() {
    for newline in ["\n", "\r\n"] {
        let source = ["::: figure", "::: figure", ":::", ":::", ""].join(newline);
        let codes: Vec<_> = lint(&source, &LintOptions::default())
            .into_iter()
            .map(|entry| entry.code)
            .collect();
        assert_eq!(codes, ["figure-group-empty", "figure-group-nested"]);
    }
}
