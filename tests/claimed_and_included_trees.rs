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
