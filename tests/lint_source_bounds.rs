#[test]
fn include_attributes_in_the_unclosed_frontmatter_range() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"{a}\n---x"}"###);
    assert!(report.contains(r##"unclosed-frontmatter"##), "{report}");
    assert!(
        report.contains(r##""endOffset":8,"startOffset":0"##),
        "{report}"
    );
}
#[test]
fn use_source_blanks_for_snippet_id_warnings() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"{$v #i}: \f"}"###);
    assert!(report.contains(r##"snippet-definition-id"##), "{report}");
    assert!(
        report.contains(r##""endOffset":8,"startOffset":0"##),
        "{report}"
    );
}
#[test]
fn exclude_code_attributes_from_bidi_scanning() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"`a`{k=\"\u202e\"}"}"###);
    assert!(report.contains(r##""diagnostics":[]"##), "{report}");
}
#[test]
fn stop_quote_refusals_at_unmarked_blank_lines() {
    let report = carve::api::json::call(r###"{"call":"lint","source":">\n\n+"}"###);
    assert!(report.contains(r##""diagnostics":[]"##), "{report}");
}
#[test]
fn report_host_refusals_inside_nested_containers() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"- :::\n x\n+"}"###);
    assert!(report.contains(r##"unclosed-container-fence"##), "{report}");
    assert!(report.contains(r##"plus-refused"##), "{report}");
    assert!(
        report.contains(r##""endOffset":10,"startOffset":9"##),
        "{report}"
    );
}
#[test]
fn scan_block_openers_in_code_captions() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"```\n```\n^ a\n = x"}"###);
    assert!(
        report.contains(r##"block-opener-without-blank-line"##),
        "{report}"
    );
    assert!(
        report.contains(r##"/children/0/caption/children/0"##),
        "{report}"
    );
}
#[test]
fn retain_the_valid_attribute_after_a_byte_order_mark() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"{\ufeff}{a}"}"###);
    assert!(
        report.contains(r##"unattached-inline-attribute"##),
        "{report}"
    );
    assert!(
        report.contains(r##""endOffset":8,"startOffset":5"##),
        "{report}"
    );
}
