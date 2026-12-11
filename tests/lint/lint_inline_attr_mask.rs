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

#[test]
fn attribute_mask_ends_at_link_destination_and_excludes_span_attributes() {
    for (source, expected) in [
        (
            "*a*{key=\"foo}*a*{key=\"foo} [x]{a=\"}\"}{key=\"foo} tail\n",
            (3, 26),
        ),
        ("[l](u){key=\"foo} x *a*{key=\"foo}{a=\"}\"} \"\n", (6, 32)),
        ("a{[l](u){#x}{}\n", (12, 14)),
        ("`c`{\"[l](u){#a b}\n", (3, 17)),
    ] {
        let ranges: Vec<_> = lint(source, &LintOptions::default())
            .into_iter()
            .filter(|entry| entry.code == "inline-attribute-as-text")
            .filter_map(|entry| entry.pos.map(|pos| (pos.start_offset, pos.end_offset)))
            .collect();
        assert_eq!(ranges, vec![expected], "{source:?}");
    }
}

#[test]
fn bracket_value_masks_work_without_attribute_scoped_rules() {
    let mut options = LintOptions::default();
    for rule in [
        "consumed-key-near-miss",
        "deprecated-table-attribute",
        "semantic-attribute-outside-span",
        "semantic-attribute-value-ignored",
        "table-attribute-invalid",
        "table-column-arity",
        "table-column-overlap",
        "table-row-count-clamped",
        "table-width-total",
    ] {
        options
            .rules
            .insert(rule.into(), carve::api::RuleSetting::Off);
    }
    let found = lint("*x*{title=\"[\"} ]{#?}\n", &options);
    assert!(
        found
            .iter()
            .all(|entry| entry.code != "inline-attribute-as-text"),
        "{found:?}"
    );
}

#[test]
fn empty_blocks_keep_formed_value_brackets_out_of_pair_scan() {
    for source in [
        "[x]{title=\"[\"}{} ]{#?}\n",
        "[x]{title=\"[\"}{}{} ]{#?}\n",
        ":x[a]{title=\"[\"}{} ]{#?}\n",
        "[y]{#y}\n\n[x]{title=\"[\"}{} ]{#?}\n",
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
