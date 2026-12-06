use carve::lint::{LintOptions, lint};

#[test]
fn formed_inline_attributes_do_not_supply_bracket_candidates() {
    for source in [
        "*x*{title=\"[\"} ]{#?}\n",
        "[x]{title=\"[\"}{.a} ]{#?}\n",
        "[a `[` b](u \"[\") ]{#?}\n",
        "[a `](u)` b](real \"[\") ]{#?}\n",
        "[a [b] c](u \"[\") ]{#?}\n",
        "`[`\n]{#?}\n",
        "[x](u \"[\")\n]{#?}\n",
    ] {
        let actual = lint(source, &LintOptions::default());
        assert!(
            actual
                .iter()
                .all(|entry| entry.code != "inline-attribute-as-text"),
            "{source:?}: {actual:?}"
        );
    }
}
