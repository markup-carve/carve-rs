use carve::api::{self, ParseOptions, RenderOptions};

#[test]
fn deleted_later_admonition_keeps_its_document_id() {
    let before = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nB.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let after = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nC.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let html = api::render_diff(&before, &after, &RenderOptions::default()).unwrap();
    assert!(html.contains("<del class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"adm-2\">"), "{html}");
    assert!(html.contains("<ins class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"adm-2\">"), "{html}");
}

#[test]
fn removed_third_admonition_keeps_its_old_id() {
    let before = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nB.\n:::\n\n::: note \"C\"\nC.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let after = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nB.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let html = api::render_diff(&before, &after, &RenderOptions::default()).unwrap();
    assert!(html.contains("<del class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"adm-3\">"), "{html}");
}

#[test]
fn surviving_admonition_with_shifted_id_is_replaced() {
    let before = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nB.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let after = api::parse("::: note \"B\"\nB.\n:::\n", &ParseOptions::default()).unwrap();
    let html = api::render_diff(&before, &after, &RenderOptions::default()).unwrap();
    assert!(html.contains("<del class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"adm-2\">"), "{html}");
    assert!(html.contains("<ins class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"adm-1\">"), "{html}");
}

#[test]
fn admonitions_without_generated_names_do_not_shift_later_ids() {
    for prefix in [
        "::: note\nA.\n:::\n\n",
        "{aria-labelledby=manual}\n::: note \"A\"\nA.\n:::\n\n",
    ] {
        let before = api::parse(
            &format!("{prefix}::: note \"B\"\nB.\n:::\n"),
            &ParseOptions::default(),
        )
        .unwrap();
        let after = api::parse("::: note \"B\"\nB.\n:::\n", &ParseOptions::default()).unwrap();
        let html = api::render_diff(&before, &after, &RenderOptions::default()).unwrap();
        assert_eq!(
            html.matches("<ins class=\"carve-diff\">").count(),
            0,
            "{html}"
        );
        assert!(html.contains("aria-labelledby=\"adm-1\""), "{html}");
    }
}

#[test]
fn prefixed_ids_are_reconciled() {
    let before = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nB.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let after = api::parse(
        "::: note \"A\"\nA.\n:::\n\n::: note \"B\"\nC.\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let mut opts = RenderOptions::default();
    opts.id_prefix = "x-".into();
    let html = api::render_diff(&before, &after, &opts).unwrap();
    assert!(html.contains("<del class=\"carve-diff\">\n  <aside class=\"admonition note\" aria-labelledby=\"x-adm-2\">"), "{html}");
}

#[test]
fn nested_footnotes_directive_does_not_shift_admonition_ids() {
    let before = api::parse(
        "Call[^a]\n\n> ::: footnotes \"Notes\"\n> :::\n\n::: note \"A\"\nA.\n:::\n\n[^a]: Note.\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let after = api::parse(
        "Call[^a]\n\n::: note \"A\"\nA.\n:::\n\n[^a]: Note.\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let html = api::render_diff(&before, &after, &RenderOptions::default()).unwrap();
    assert_eq!(
        html.matches("<ins class=\"carve-diff\">").count(),
        0,
        "{html}"
    );
    assert!(html.contains("aria-labelledby=\"adm-1\""), "{html}");
}
