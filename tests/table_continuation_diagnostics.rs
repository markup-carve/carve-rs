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

#[test]
fn resolved_link_in_a_continuation_uses_its_definition() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"||\n+[x]|\n[x]: u"}"##);
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}

#[test]
fn nul_does_not_move_continuation_offsets() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"|\u0000|\n+|x|"}"##);
    assert!(report.contains(r#"table-row-cell-count"#), "{report}");
    assert!(
        report.contains(r#""endOffset":8,"startOffset":4"#),
        "{report}"
    );
}

#[test]
fn tag_on_the_original_line_uses_the_row() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"|<x>|\n+x|"}"##);
    assert!(report.contains(r#"bare-html-tag"#), "{report}");
    assert!(
        report.contains(r#""path":"/children/0/children/0/children/0""#),
        "{report}"
    );
}

#[test]
fn literal_pair_on_the_original_line_uses_the_cell_paragraph() {
    let report = carve::api::json::call(r##"{"call":"lint","source":"|**x**|\n+x|"}"##);
    assert!(
        report.contains(r#"markdown-strong-double-star"#),
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/0/children/0/children/0/children/0""#),
        "{report}"
    );
}
