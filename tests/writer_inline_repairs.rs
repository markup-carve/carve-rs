#[test]
fn recognize_only_source_blanks_before_line_comments() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":" [a]: u\n\f%%","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"\\[a]: u\n\f%%\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
