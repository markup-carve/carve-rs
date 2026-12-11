//! carve-rs#4792: link text holding escaped closing brackets after a lone `[` writes back as the source.

use carve::api::{Carve, ImportFormat, ImportOptions, ParseOptions, RenderOptions, WriteOptions};

#[test]
fn link_text_closers_after_a_lone_bracket_format_unchanged() {
    let carve = Carve::new();
    let opts = WriteOptions::default();
    for source in [
        "\\[a \\[[b\\]\\] c](x)\n",
        "*x [b\\]](u)*\n",
        "/\\[x [b\\] c](u)/\n",
        "*\\[[b\\]](u)*\n",
        "> \\[a \\[[b\\]\\] c](x)\n",
        "- *x [b\\]](u)*\n",
    ] {
        let written = carve
            .format_with_diagnostics(source, &carve::api::FormatOptions::default())
            .unwrap();
        assert_eq!(written.source, source);
        assert!(
            written.diagnostics.is_empty(),
            "{source:?}: {:?}",
            written.diagnostics
        );
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        let supplied = carve.write_with_diagnostics(&tree, &opts).unwrap();
        assert!(
            supplied.diagnostics.is_empty(),
            "{source:?}: {:?}",
            supplied.diagnostics
        );
        let again = carve
            .parse(&supplied.source, &ParseOptions::default())
            .unwrap();
        assert_eq!(
            carve
                .render_tree(&again, &RenderOptions::default())
                .unwrap(),
            carve.render_tree(&tree, &RenderOptions::default()).unwrap(),
            "{source:?} wrote {:?}",
            supplied.source
        );
    }
}

#[test]
fn html_import_keeps_the_link() {
    let carve = Carve::new();
    let imported = carve
        .import_document(
            "<p>[a [<a href=\"x\">b]] c</a></p>\n",
            &ImportOptions::new(ImportFormat::Html),
        )
        .expect("the import succeeds");
    let written = carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes");
    assert_eq!(written.source, "\\[a \\[[b\\]\\] c](x)\n");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}
