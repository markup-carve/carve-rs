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
#[test]
fn verify_references_after_the_required_leading_blank() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":" ---\n[][\nx]","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"\n---\n[][\nx]\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn read_retained_byte_order_marks_in_their_line_context() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"\n﻿\n+\nx","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"\n﻿\n+\nx\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn keep_bare_emphasis_after_a_retained_byte_order_mark() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"\n﻿*a*:","options":{}}"####,
    );
    assert!(report.contains(r####""source":"\n﻿*a*:\n""####), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn report_an_omitted_title_only_at_its_field() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"::: \"\\ \"","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":":::\n\n:::\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(report.contains(r#""path":"/children/0/title""#), "{report}");
}
#[test]
fn keep_an_unspellable_title_out_of_nonempty_divs() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"::: \"\\ \"\na","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":":::\na\n:::\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(report.contains(r#""path":"/children/0/title""#), "{report}");
}
#[test]
fn omit_a_caption_with_no_spellable_content() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"![]()\n^ \r","options":{}}"####,
    );
    assert!(report.contains(r####""source":"![]()\n""####), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/caption""#),
        "{report}"
    );
}
#[test]
fn keep_a_surviving_item_when_its_sibling_comment_moves() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"- - ::: |\n%%","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":"- - ::: |\n    :::\n\n  %%\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/0/children/1""#),
        "{report}"
    );
}
#[test]
fn protect_a_typed_opener_before_a_lost_carriage_return() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"---x\r","options":{}}"####,
    );
    assert!(report.contains(r####""source":" ---x\r\n""####), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/1/value""#),
        "{report}"
    );
}
#[test]
fn locate_every_text_field_lost_at_a_line_ending() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"\r\r\n\r","options":{}}"####,
    );
    assert!(report.contains(r####""source":"\r\n\r\n""####), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        2,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/0/value""#),
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/2/value""#),
        "{report}"
    );
}
#[test]
fn keep_required_container_closers_on_lazy_source_recovery() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":":::\n> - [\n- ][]","options":{}}"####,
    );
    assert!(
        report.contains(r####""source":":::\n> - [\n- ][]\n:::\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
