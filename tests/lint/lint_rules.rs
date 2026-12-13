//! Rule shapes beyond the spec's per-rule pairs, which `lint_clauses.rs` runs (C2-W-106).

use carve::lint::{LintOptions, lint};

#[test]
fn lint_non_descriptive_link_text_content_and_exemptions() {
    let mut options = LintOptions::default();
    options.rules.insert(
        "non-descriptive-link-text".into(),
        carve::api::RuleSetting::On,
    );
    for (source, expected) in [
        ("[here](x){aria-label=\"Install docs\"}", 0),
        ("[here](x){ARIA-LABEL=\"Install docs\"}", 0),
        ("[click /here/](y)", 1),
        ("[Read  *More*](y)", 1),
        ("[here](x){aria-label=\"here\"}", 1),
        ("[here](x){aria-label=\"\"}", 1),
        ("[here][missing]", 0),
        ("[here ![i](a.png)](x)", 0),
    ] {
        let actual = lint(source, &options)
            .iter()
            .filter(|finding| finding.code == "non-descriptive-link-text")
            .count();
        assert_eq!(actual, expected, "{source}");
    }
}

/// C2-B-044: the split is reported for a one-letter roman-letter first
/// marker with fewer than three blank lines before the next list.
#[test]
fn ordered_list_kind_split_bounds() {
    let reports = |source: &str| {
        lint(source, &LintOptions::default())
            .iter()
            .any(|d| d.code == "ordered-list-kind-split")
    };
    for source in [
        "v. a\nvi. b\n",
        "v. a\n\nvi. b\n",
        "v. a\n\n\nvi. b\n",
        "i) a\nj) b\n",
        "I.  a\nJ.  b\n",
    ] {
        assert!(reports(source), "{source:?}");
    }
    for source in [
        "v. a\n\n\n\nvi. b\n",
        "b. a\nii. b\n",
        "v. a\nw. b\nvi. c\n",
        "i. a\nJ. b\n",
    ] {
        assert!(!reports(source), "{source:?}");
    }
}
