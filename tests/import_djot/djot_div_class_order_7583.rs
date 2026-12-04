use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn named_div_keeps_its_class_before_block_attributes() {
    let cases = [
        (
            "{.foo}\n::: sidebar\nx\n:::\n",
            "{.foo}\n::: sidebar\nx\n:::\n",
        ),
        (
            "{.foo .bar #i key=v}\n::: sidebar\nx\n:::\n",
            "{#i .foo .bar key=v}\n::: sidebar\nx\n:::\n",
        ),
        (
            "{#i key=one}\n::: panel\nx\n:::\n",
            "{#i key=one}\n::: panel\nx\n:::\n",
        ),
        (
            ":::: outer\n{.inner-extra #i k=v}\n::: inner\ny\n:::\n::::\n",
            ":::: outer\n{#i .inner-extra k=v}\n::: inner\ny\n:::\n::::\n",
        ),
        (
            "{.outside}\n:::: outer\n{.inside}\n::: inner\ny\n:::\n::::\n",
            "{.outside}\n:::: outer\n{.inside}\n::: inner\ny\n:::\n::::\n",
        ),
        (
            "> {.foo}\n> ::: sidebar\n> x\n> :::\n",
            "> {.foo}\n> ::: sidebar\n> x\n> :::\n",
        ),
        (
            "- {.foo}\n  ::: sidebar\n  x\n  :::\n",
            "- {.foo}\n  ::: sidebar\n  x\n  :::\n",
        ),
        ("{.foo .bar}\nx\n", "{.foo .bar}\nx\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(imported(input), expected, "{input:?}");
    }
}
