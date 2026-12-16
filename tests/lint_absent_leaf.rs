//! C2-I-120: a line outside a leaf cannot extend the paragraph at byte zero.

use carve::lint::{LintOptions, lint};

#[test]
fn thematic_break_does_not_close_a_strong_opener() {
    for source in ["*a\n\n***\n", "*a `b* c`\n\n***\n", "*a\n\nb*\n\n***\n"] {
        let findings = lint(source, &LintOptions::default());
        assert!(
            findings
                .iter()
                .any(|d| d.code == "unclosed-inline-emphasis"),
            "{source:?}"
        );
    }
}
