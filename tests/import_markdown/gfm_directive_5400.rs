//! GFM directive parsing is independent of Carve attribute-name validation.
use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn invalid_attribute_name_does_not_hide_the_directive() {
    let input = ":::note{5=v a=b}\nx\n:::\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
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
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
    }
    let result = Carve::new()
        .import_document(
            ":::note{#one .wide a=\"two words\"}\nx\n:::\n",
            &ImportOptions::new(ImportFormat::Gfm),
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

#[test]
fn directive_probe_ignores_code_and_keeps_literal_fences() {
    let importer = Carve::new();
    let code_then_text = "```\n:::note\n```\n\n::: bogus words\nx\n:::\n";
    let result = importer
        .import_document(code_then_text, &ImportOptions::new(ImportFormat::Markdown))
        .unwrap();
    assert_eq!(
        result.source,
        "```\n:::note\n```\n\n\\::: bogus words\nx\n\\:::\n"
    );

    let trailing = importer
        .import_document(
            ":::note   \nx\n:::\n",
            &ImportOptions::new(ImportFormat::Gfm),
        )
        .unwrap();
    assert_eq!(trailing.source, "::: note\nx\n:::\n");

    let unmatched = importer
        .import_document(
            ":::note\nx\n:::\n\n::::\n",
            &ImportOptions::new(ImportFormat::Markdown),
        )
        .unwrap();
    assert_eq!(unmatched.source, "::: note\nx\n:::\n\n\\::::\n");

    let invalid_fence = importer
        .import_document(
            "```a`\n\n:::note\nx\n:::\n",
            &ImportOptions::new(ImportFormat::Markdown),
        )
        .unwrap();
    assert!(invalid_fence.source.contains("::: note\nx\n:::"));

    let incomplete_title = importer
        .import_document(
            ":::note[broken\nx\n:::\n",
            &ImportOptions::new(ImportFormat::Markdown),
        )
        .unwrap();
    assert!(incomplete_title.source.starts_with("\\:::note[broken"));

    for container_code in ["> ```\n> x\n", "- ```\n  x\n"] {
        let input = format!("{container_code}\n:::note\ny\n:::\n");
        let result = importer
            .import_document(&input, &ImportOptions::new(ImportFormat::Markdown))
            .unwrap();
        assert!(result.source.contains("::: note\ny\n:::"), "{input:?}");
    }

    let indented_code = importer
        .import_document(
            "    :::note\n\n::: bogus words\nx\n:::\n",
            &ImportOptions::new(ImportFormat::Markdown),
        )
        .unwrap();
    assert!(indented_code.source.contains("\\::: bogus words\nx\n\\:::"));
}
