use carve::api::{DiagnosticCode, HtmlImportOptions, RecordCode, import_document};

#[test]
fn blank_continuations_keep_the_structural_loss() -> Result<(), Box<dyn std::error::Error>> {
    for blank in ["", " ", "\t", "\n"] {
        let html = format!("<p><code>a\n{blank}\nb</code></p>");
        let result = import_document(&html, HtmlImportOptions::default())?;
        assert_eq!(result.source, format!("`a\n{blank}\nb`\n"));
        let [loss] = result.diagnostics.as_slice() else {
            return Err("expected one code loss".into());
        };
        assert_eq!(
            loss.code,
            RecordCode::Known(DiagnosticCode::StructureUnspellable)
        );
        assert_eq!(loss.path.as_deref(), Some("/children/0/children/0"));
    }
    Ok(())
}
