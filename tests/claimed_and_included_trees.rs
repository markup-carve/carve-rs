#[test]
fn clear_inactive_reference_copies() {
    let report = carve::api::json::call(
        r####"{"call":"parse","source":":::details\n[k]\n:::\n[k]: u","options":{"extensions":["carve.details"]}}"####,
    );
    assert_eq!(report.matches(r#""href":"u""#).count(), 2, "{report}");
    assert!(
        !report
            .split_once("\"slots\":{")
            .expect("body slot")
            .1
            .split_once("\"source\"")
            .expect("extension source")
            .0
            .contains("\"href\""),
        "{report}"
    );
}
#[test]
fn generate_a_heading_id_only_in_the_selected_view() {
    let report = carve::api::json::call(
        r####"{"call":"parse","source":":::details\n= a\n:::","options":{"extensions":["carve.details"]}}"####,
    );
    assert_eq!(report.matches("\"generatedId\"").count(), 1, "{report}");
    assert!(
        report
            .split_once("\"slots\":{")
            .expect("body slot")
            .0
            .contains("\"generatedId\""),
        "{report}"
    );
}
#[test]
fn preserve_the_language_field_of_a_code_include() {
    let report = carve::api::json::call(
        r####"{"call":"parse","source":"{:a}\n{{ a @code }}","files":{"a":""}}"####,
    );
    assert_eq!(report.matches(r#""lang":"a""#).count(), 2, "{report}");
    assert!(!report.contains("keyValues"), "{report}");
}
#[test]
fn locate_a_failed_include_in_its_parent_tree() {
    let report =
        carve::api::json::call(r####"{"call":"parseWithDiagnostics","source":"{{ a }}"}"####);
    assert!(report.contains("include-no-resolver"), "{report}");
    assert!(report.contains(r#""path":"/children/0""#), "{report}");
}
#[test]
fn discard_diagnostics_from_a_failed_section_lookup() {
    let report = carve::api::json::call(
        r####"{"call":"parseWithDiagnostics","source":"{{ a#i }}","files":{"a":"```"}}"####,
    );
    assert!(report.contains("include-section"), "{report}");
    assert!(!report.contains("unclosed-code-fence"), "{report}");
}
