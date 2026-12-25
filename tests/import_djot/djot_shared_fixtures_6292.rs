use carve::api::{Carve, ImportFormat, ImportOptions};

/// The expected sources are what carve-js writes.
fn check(cases: &[(&str, &str)]) {
    for (input, expected) in cases {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Djot))
            .expect("Djot import succeeds");
        assert_eq!(imported.source, *expected, "{input:?}");
    }
}

#[test]
fn a_closed_div_leaves_no_lazy_paragraph() {
    check(&[
        ("- ::: w\n  a\n  :::\nx\n", "- ::: w\n  a\n  :::\n\nx\n"),
        (
            "- ::: w\n  a\n  :::\n  {.a}\nx\n",
            "- ::: w\n  a\n  :::\n\nx\n",
        ),
        ("> ::: w\n> a\n> :::\nx\n", "> ::: w\n> a\n> :::\n\nx\n"),
        (
            "- ::: w\n  a\n  :::\n  b\nx\n",
            "- ::: w\n  a\n  :::\n\n  b\n  x\n",
        ),
        ("- ::: w\n  a\nx\n", "- ::: w\n  a\n  x\n  :::\n"),
        (
            "- ::: outer\n  > :::: inner\n  > a\n  > :::\nx\n",
            "- :::: outer\n  > ::: inner\n  > a\n  > \\:::\n  > x\n  > :::\n  ::::\n",
        ),
    ]);
}

#[test]
fn paragraphs_of_a_div_in_a_tight_item_are_tight() {
    check(&[(
        "- ::: w\n  a\n\n  more\n  :::\n",
        "- ::: w\n  a\n  more\n  :::\n",
    )]);
}

#[test]
fn a_link_definition_over_two_lines_leaves_no_lazy_paragraph() {
    check(&[
        (": [r]: /x\n    deep\nfoo\n", ":: %%\n: %%\n\nfoo\n"),
        ("- [r]: /x\n    deep\nfoo\n", "- %%\n\nfoo\n"),
        ("- [r]: /x\nfoo\n", "- %%\n\nfoo\n"),
    ]);
}

#[test]
fn an_unresolved_label_ends_at_its_own_bracket() {
    check(&[
        ("[a][b `]` c]\n", "\\[a][b \\`]` c]\n"),
        ("[a][b[c]](x) d]\n", "\\[a]\\[b\\[c]](x) d]\n"),
        ("[a][b `[` d]\n", "[a][b `[` d]\n"),
        ("[a][b `]` c]{.x}\n", "\\[a][b \\`]` c]{.x}\n"),
        ("![a][b `]` c]\n", "!\\[a][b \\`]` c]\n"),
        ("[a][b <http://x]y> c]\n", "\\[a][b \\<http://x]y> c]\n"),
        ("[b][a \\[]\n", "[b][a []\n"),
        ("[b][`[` \\[]\n", "[b][`[` []\n"),
        ("> ![a][b]{.x\n> .y}\n", "> ![a][b]{.x .y}\n"),
    ]);
}

#[test]
fn a_heading_in_a_note_resolves_no_reference() {
    check(&[
        (
            "[^1]: # `x-y`\n\n[^1] [t][`x-y`]\n",
            "[^1]: {#x-y}\n  = `x-y`\n\n[^1] [t][`x-y`]\n",
        ),
        (
            "# `x-y`\n\n[^1]: # `x-y`\n\n[^1] [t][`x-y`]\n",
            "= `x-y`\n\n[^1]: {#x-y-1}\n  = `x-y`\n\n[^1] \\[t][\\`x-y`]\n",
        ),
    ]);
}
