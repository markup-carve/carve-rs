#[test]
fn restore_authored_inline_hosts() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"::: warning \"\\---->\"\nx\n:::","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"::: warning \"\\---->\"\nx\n:::\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
