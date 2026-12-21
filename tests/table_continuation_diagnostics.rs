#[test]
fn extra_column_keeps_its_unresolved_reference() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"||\n+|[x][]|"}"##);
    assert!(report.contains(r#"unresolved-reference-link"#), "{report}");
    assert!(report.contains("table-row-cell-count"), "{report}");
}

#[test]
fn original_fragment_keeps_its_footnote() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"|[^x]|\n+x|"}"##);
    assert!(report.contains(r#"unresolved-footnote"#), "{report}");
    assert!(
        report.contains(r#""endOffset":5,"startOffset":1"#),
        "{report}"
    );
}
