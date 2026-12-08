//! Ports the 0.1 assertions in `tests/a_quote_fence_below_a_quote_lints.rs`.

use carve::lint::{LintOptions, lint};

fn findings(source: &str, code: &str) -> Vec<carve::diagnostic::Diagnostic> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == code)
        .collect()
}

#[test]
fn marked_quote_followed_by_quote_fence_in_list_item() {
    let source = "- > a\n  ::: >\n  b\n  :::\n";
    let found = findings(source, "quote-fence-ends-the-quote-above");
    assert_eq!(found.len(), 1, "{found:?}");
    let pos = found[0].pos.expect("quote fence position");
    assert_eq!(
        (pos.start_line, pos.start_column, pos.start_offset),
        (2, 3, 8)
    );
    assert_eq!(
        found[0].message,
        "A \"::: >\" opener ENDS that quote and opens a sibling one; the two render as adjacent blockquotes, not one nested in the other. Write \"> ::: >\" to nest it, or leave a blank line to make two quotes deliberate."
    );
    assert!(found[0].path.is_some());
    let mut off = LintOptions::default();
    off.rules.insert(
        "quote-fence-ends-the-quote-above".into(),
        carve::api::RuleSetting::Off,
    );
    assert!(
        !lint(source, &off)
            .iter()
            .any(|finding| finding.code == "quote-fence-ends-the-quote-above")
    );
}

#[test]
fn quote_fence_requires_sibling_in_same_list_item() {
    for source in [
        "- > a\n  > ::: >\n  > b\n  > :::\n",
        "- > a\n::: >\nb\n:::\n",
        "- > a\n\n  ::: >\n  b\n  :::\n",
    ] {
        assert!(
            findings(source, "quote-fence-ends-the-quote-above").is_empty(),
            "{source:?}"
        );
    }
    assert_eq!(
        findings(
            "- > a\n  > \n  ::: >\n  b\n  :::\n",
            "quote-fence-ends-the-quote-above"
        )
        .len(),
        1
    );
}
