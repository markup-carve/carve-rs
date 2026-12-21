#[test]
fn include_attributes_in_the_unclosed_frontmatter_range() {
    let report = carve::api::json::call(r###"{"call":"lint","source":"{a}\n---x"}"###);
    assert!(report.contains(r##"unclosed-frontmatter"##), "{report}");
    assert!(
        report.contains(r##""endOffset":8,"startOffset":0"##),
        "{report}"
    );
}
