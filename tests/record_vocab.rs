use carve::api::{Assessment, DiagnosticChannel, DiagnosticCode, Entry, Fidelity, Severity};

#[test]
fn pinned_codes_have_typed_round_trips() {
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../spec-data/lint-rules.json")).unwrap();
    for row in catalog["rules"].as_array().unwrap() {
        let code = row["id"].as_str().unwrap();
        let typed = DiagnosticCode::from_catalog(code).unwrap();
        assert_eq!(typed.as_str(), code);
    }
    assert!(DiagnosticCode::from_catalog("host/example").is_none());
}

#[test]
fn record_accessors_preserve_wire_strings() {
    let entry = Entry::new("bare-html-tag", "warning", "parse", "message");
    assert_eq!(entry.typed_code(), Some(DiagnosticCode::BareHtmlTag));
    assert_eq!(entry.typed_severity(), Some(Severity::Warning));
    assert_eq!(entry.typed_channel(), Some(DiagnosticChannel::Parse));
    assert_eq!(
        serde_json::to_value(&entry).unwrap()["code"],
        "bare-html-tag"
    );

    let assessment = Assessment::new(1, "degraded", "inferred");
    assert_eq!(assessment.typed_fidelity(), Some(Fidelity::Degraded));
    assert_eq!(assessment.typed_confidence().unwrap().as_str(), "inferred");

    let custom = Entry::new("host/example", "notice", "host/channel", "message");
    assert_eq!(custom.typed_code(), None);
    assert_eq!(custom.typed_severity(), None);
    assert_eq!(custom.typed_channel(), None);
}
