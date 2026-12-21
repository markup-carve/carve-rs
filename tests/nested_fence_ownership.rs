#[test]
fn hold_the_indented_blank_until_the_comment_body_ends() {
    let report = carve::api::json::call(r####"{"call":"parse","source":"::: |\n%%%\n \nx"}"####);
    assert!(report.contains(r#""value":" \nx""#), "{report}");
}
#[test]
fn exclude_trailing_blanks_when_only_the_parent_closes() {
    let report = carve::api::json::call(
        r####"{"call":"parseWithDiagnostics","source":"::: |\n%%%\n\n:::"}"####,
    );
    assert!(
        report.contains(r#""endOffset":9,"startOffset":6"#),
        "{report}"
    );
    assert!(report.contains(r#""endLine":2,"endOffset":9"#), "{report}");
}
#[test]
fn close_the_attached_region_with_its_quote() {
    let report = carve::api::json::call(r####"{"call":"render","source":"- +\n> :::\nx"}"####);
    assert!(report.contains(r"</ul>\n<p>x</p>"), "{report}");
}
