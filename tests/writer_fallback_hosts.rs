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
#[test]
fn preserve_table_formatting_when_a_caption_needs_recovery() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"|a|\n^ \\---->","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"| a |\n^ \\---->\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn restore_the_original_byte_in_an_attributed_image() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"![\u0000][]{.x}","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"![\u0000][]{.x}\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
