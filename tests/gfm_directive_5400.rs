//! GFM directive parsing is independent of Carve attribute-name validation.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn invalid_attribute_name_does_not_hide_the_directive() {
    let input = ":::note{5=v a=b}\nx\n:::\n";
    let result = Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "{a=b}\n::: note\nx\n:::\n");
    assert!(
        result.diagnostics.iter().any(|d| {
            d.code == "import-attribute-dropped"
                && d.message == "Attribute 5 dropped: a name that is no key"
        }),
        "{:?}",
        result.diagnostics
    );
}

#[test]
fn neighboring_directive_names_and_attributes_stay_containers() {
    for (input, expected) in [
        (":::note\nx\n:::\n", "::: note\nx\n:::\n"),
        (":::note{a=b}\nx\n:::\n", "{a=b}\n::: note\nx\n:::\n"),
        (
            ":::note{class=wide}\nx\n:::\n",
            "{.wide}\n::: note\nx\n:::\n",
        ),
        (":::1note{a=b}\nx\n:::\n", "{a=b}\n::: 1note\nx\n:::\n"),
    ] {
        let result = Carve::new()
            .import_from(
                input,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
    }
    let result = Carve::new()
        .import_from(
            ":::note{#one .wide a=\"two words\"}\nx\n:::\n",
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert!(result.source.contains("::: note"), "{}", result.source);
    assert!(result.source.contains("#one"), "{}", result.source);
    assert!(result.source.contains(".wide"), "{}", result.source);
    assert!(
        result.source.contains("a=\"two words\""),
        "{}",
        result.source
    );
}
