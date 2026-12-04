//! carve-rs#5121: leading Djot YAML stays metadata through the HTML bridge.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn leading_yaml_survives_import() {
    let host = Carve::new();
    for (input, expected) in [
        (
            "---\nlabel: x\n---\n\nText\n",
            "---\nlabel: x\n---\n\nText\n",
        ),
        (
            "--- yaml\nlabel: x\n---\nText",
            "---\nlabel: x\n---\n\nText\n",
        ),
        ("---\n- item\n---\nText", "---\n- item\n---\n\nText\n"),
        (
            "---\n{title: \"#x\"}\n---\nText",
            "---\n{title: \"#x\"}\n---\n\nText\n",
        ),
        (
            "---\n[one, #two]\n---\nText",
            "---\n[one, #two]\n---\n\nText\n",
        ),
    ] {
        let result = host
            .import_from(
                input,
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
        assert_eq!(
            host.render_tree(&result.tree, &Options::default()).unwrap(),
            "<p>Text</p>"
        );
    }
}

#[test]
fn glued_yaml_name_is_ordinary_djot() {
    let result = Carve::new()
        .import_from(
            "---yaml\nkey: x\n---\nText",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "—yaml\nkey: x\n—\nText\n");
}

#[test]
fn a_brace_collection_without_a_mapping_is_ordinary_djot() {
    let result = Carve::new()
        .import_from(
            "---\n{foo}\n---\nText",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "***\n\n\\{foo}\n—\nText\n");
}

#[test]
fn an_empty_mapping_key_is_ordinary_djot() {
    let result = Carve::new()
        .import_from(
            "---\n: x\n---\nText",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "***\n\n:: x\n: %%\n\n***\n\nText\n");
}
