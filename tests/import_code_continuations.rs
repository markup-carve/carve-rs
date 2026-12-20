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

#[test]
fn joined_continuation_keeps_the_earlier_break() -> Result<(), Box<dyn std::error::Error>> {
    let result = import_document(
        "<p><code>a\n|x\n y|\nz</code></p>",
        HtmlImportOptions::default(),
    )?;
    assert_eq!(result.source, "`a\n|x  y| z`\n");
    let [loss] = result.diagnostics.as_slice() else {
        return Err("expected one field loss".into());
    };
    assert_eq!(
        loss.code,
        RecordCode::Known(DiagnosticCode::FieldUnspellable)
    );
    assert_eq!(loss.path.as_deref(), Some("/children/0/children/0/value"));
    Ok(())
}
