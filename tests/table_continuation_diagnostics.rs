#[test]
fn extra_column_keeps_its_unresolved_reference() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"||\n+|[x][]|"}"##);
    assert!(report.contains(r#"unresolved-reference-link"#), "{report}");
    assert!(report.contains("table-row-cell-count"), "{report}");
}
