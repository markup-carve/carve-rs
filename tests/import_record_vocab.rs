use carve::api::{DiagnosticChannel, DiagnosticCode, Severity};
use serde::Deserialize;

#[derive(Deserialize)]
struct Catalog {
    codes: Vec<Code>,
}

#[derive(Deserialize)]
struct Code {
    id: String,
    severity: String,
    channel: String,
}

#[test]
fn html_import_codes_have_typed_record_accessors() -> Result<(), Box<dyn std::error::Error>> {
    let catalog: Catalog = serde_json::from_str(include_str!("../spec-data/import-html.json"))?;
    for row in &catalog.codes {
        let code = DiagnosticCode::from_catalog(&row.id).ok_or("catalog code is not typed")?;
        assert_eq!(code.as_str(), row.id);
        assert!(Severity::from_wire(&row.severity).is_some());
        assert!(DiagnosticChannel::from_wire(&row.channel).is_some());
    }
    Ok(())
}
