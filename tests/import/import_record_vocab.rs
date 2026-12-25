use carve::api::{
    self, Carve, DiagnosticChannel, DiagnosticCode, ImportFormat, ImportOptions, ParseOptions,
    RecordCode, Severity,
};
use carve::export::{self, EXPORT_LOSS_CODES, ExportOptions};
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
fn html_import_codes_have_typed_record_fields() -> Result<(), Box<dyn std::error::Error>> {
    let catalog: Catalog = serde_json::from_str(include_str!("../../spec-data/import-html.json"))?;
    for row in &catalog.codes {
        let code = DiagnosticCode::from_catalog(&row.id).ok_or("catalog code is not typed")?;
        assert_eq!(code.as_str(), row.id);
        assert!(Severity::from_wire(&row.severity).is_some());
        assert!(DiagnosticChannel::from_wire(&row.channel).is_some());
    }
    Ok(())
}

#[test]
fn gfm_assessments_and_export_losses_are_known_codes() -> Result<(), Box<dyn std::error::Error>> {
    let imported =
        Carve::new().import_document("Hello\n", &ImportOptions::new(ImportFormat::Gfm))?;
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| { entry.code == RecordCode::Known(DiagnosticCode::MarkdownParagraph) })
    );

    for code in EXPORT_LOSS_CODES {
        assert!(
            DiagnosticCode::from_catalog(code.as_str()).is_some(),
            "{}",
            code.as_str()
        );
    }
    let tree = api::parse("::: wrapper\nx\n:::\n", &ParseOptions::default())?;
    let mut options = ExportOptions::default();
    options.roundtrip = Some(true);
    let exported = export::to_markdown(&tree, &options)?;
    assert!(exported.diagnostics.iter().any(|entry| {
        entry.code == RecordCode::Known(DiagnosticCode::MarkdownContainerFlattened)
    }));
    Ok(())
}
