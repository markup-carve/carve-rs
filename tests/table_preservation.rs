use carve::api::{
    self, Error, Options, PreservationTarget, TableFeature, TablePreservationOptions,
};

#[test]
fn empty_document_is_incomplete_for_all_targets() {
    let tree = api::parse("", &Options::default()).unwrap();
    for target in [
        PreservationTarget::Html,
        PreservationTarget::Markdown,
        PreservationTarget::Plain,
        PreservationTarget::Ansi,
    ] {
        let report =
            api::assess_table_preservation(&tree, target, TablePreservationOptions::default())
                .unwrap();
        assert_eq!(report.total_diagnostics, 0);
        assert!(!report.complete);
        assert_eq!(report.checked, TableFeature::ALL);
        assert_eq!(report.unchecked.len(), 4);
    }
}

#[test]
fn basic_header_table_survives_html() {
    let tree = api::parse("|= Name |= Qty |\n| Apples | 3 |\n", &Options::default()).unwrap();
    let report = api::assess_table_preservation(
        &tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert_eq!(report.total_diagnostics, 0);
    let combined = api::render_with_table_preservation(
        &tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    let rendered = api::render_tree_with_diagnostics(&tree, &Options::default()).unwrap();
    assert_eq!(combined.output, rendered.html);
    assert_eq!(combined.diagnostics, rendered.diagnostics);
    let from_source = api::render_with_table_preservation(
        "|= Name |= Qty |\n| Apples | 3 |\n",
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert_eq!(from_source.output, combined.output);
}

#[test]
fn strict_loss_refuses_even_with_zero_detail_cap() {
    let tree = api::parse("|= Name |= Qty |\n| Apples | 3 |\n", &Options::default()).unwrap();
    let options = TablePreservationOptions {
        max_diagnostics: 0,
        strict_preservation: true,
        ..Default::default()
    };
    let result = api::assess_table_preservation(&tree, PreservationTarget::Plain, options);
    match result {
        Err(Error::Preservation { report }) => {
            assert!(report.total_diagnostics > 0);
            assert!(report.diagnostics.is_empty());
            assert!(report.truncated);
        }
        other => panic!("expected strict refusal: {other:?}"),
    }
}
