use carve::lint::{LintOptions, RuleSetting, lint};

#[test]
fn style_checks_require_selection() {
    for (id, source) in [
        ("block-opener-overindented", "  = Heading"),
        ("fence-closer-indented", "```js\na\n  ```"),
        ("figure-group-single-panel", "::: figure\n| a |\n:::"),
        ("heading-marker-mixed", "= A\n\n# B"),
        ("list-item-block-overindented", "- a\n\n    > b"),
        ("plus-attach", "- +\ntext"),
        ("slash-emphasis-across-lines", "A /very\nlong/ phrase"),
        ("table-column-arity", "{aligns=left}\n| a | b |"),
    ] {
        let found = |options: &LintOptions| lint(source, options).iter().any(|d| d.code == id);
        let mut options = LintOptions::default();
        assert!(!found(&options), "{id}");
        options.upgrade = true;
        assert!(!found(&options), "{id}");
        options.rules.insert(id.into(), RuleSetting::On);
        assert!(found(&options), "{id}");
    }
}

#[test]
fn template_openings_and_protected_delimiters() {
    for (source, count) in [
        ("A {{ *bold* {.cl} }}.", 0),
        ("Use {title=\"{x}\"} and {only} here.", 2),
        ("Page {page} of {pages}{{suffix}}.", 0),
        (r#"Use {{ {title="See {.red} here"} }}"#, 0),
        (r"*.js src/\}*", 1),
        ("Page {_page} of {total}", 0),
        ("= Hello {{ x *and {.test}* }}", 0),
        ("*.NET {/oops*", 0),
        ("*.NET /}*", 0),
        ("*.NET `docs/`*", 0),
        ("*.NET {/em/}*", 0),
        ("*.NET [docs](/guide)*", 0),
    ] {
        let found = lint(source, &LintOptions::default())
            .into_iter()
            .filter(|d| matches!(d.code, "glob-shaped-strong" | "unattached-inline-attribute"))
            .count();
        assert_eq!(found, count, "{source}");
    }
    let offsets: Vec<_> = lint("Use {href={{url}}} here.", &LintOptions::default())
        .into_iter()
        .filter(|d| d.code == "unattached-inline-attribute")
        .filter_map(|d| d.pos.map(|p| p.start_offset))
        .collect();
    assert_eq!(offsets, [4]);
    let ranges: Vec<_> = lint("Hi {.x}{.y}{{name}}", &LintOptions::default())
        .into_iter()
        .filter(|d| d.code == "unattached-inline-attribute")
        .filter_map(|d| d.pos.map(|p| (p.start_offset, p.end_offset)))
        .collect();
    assert_eq!(ranges, [(3, 11)]);
}
