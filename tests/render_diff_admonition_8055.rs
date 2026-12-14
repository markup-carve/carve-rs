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
