#[test]
fn hold_the_indented_blank_until_the_comment_body_ends() {
    let report = carve::api::json::call(r####"{"call":"parse","source":"::: |\n%%%\n \nx"}"####);
    assert!(report.contains(r#""value":" \nx""#), "{report}");
}
