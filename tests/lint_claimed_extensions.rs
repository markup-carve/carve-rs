#[test]
fn lint_the_claimed_tree_without_wiki_target_metadata() {
    let report = carve::api::json::call(
        r###"{"call":"lint","source":":wiki[{a}|x]","options":{"extensions":["carve.wiki"]}}"###,
    );
    assert!(report.contains(r##""diagnostics":[]"##), "{report}");
}
#[test]
fn omit_references_consumed_by_a_citation_key() {
    let report = carve::api::json::call(
        r###"{"call":"lint","source":":cite[[^x]a]","options":{"extensions":["carve.cite"]}}"###,
    );
    assert!(report.contains(r##""diagnostics":[]"##), "{report}");
}
#[test]
fn check_the_fallback_title_for_open_emphasis() {
    let report = carve::api::json::call(
        r###"{"call":"lint","source":":::details \" *a\"","options":{"extensions":["carve.details"]}}"###,
    );
    assert!(report.contains(r##"unclosed-inline-emphasis"##), "{report}");
    assert!(
        report.contains(r##"/children/0/fallback/0/children/0"##),
        "{report}"
    );
}
#[test]
fn locate_body_findings_in_the_claimed_slot() {
    let report = carve::api::json::call(
        r###"{"call":"lint","source":":::details\na{x}\n:::","options":{"extensions":["carve.details"]}}"###,
    );
    assert!(report.contains(r##"/children/0/slots/body/0"##), "{report}");
}
