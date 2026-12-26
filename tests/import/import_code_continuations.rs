use carve::api::{DiagnosticCode, HtmlImportOptions, RecordCode, import_document};

#[test]
fn blank_continuations_are_written_as_spaces() -> Result<(), Box<dyn std::error::Error>> {
    for blank in ["", " ", "\t", "\n"] {
        let html = format!("<p><code>a\n{blank}\nb</code></p>");
        let result = import_document(&html, HtmlImportOptions::default())?;
        let joined = blank.replace('\n', " ");
        assert_eq!(result.source, format!("`a {joined} b`\n"));
        let [loss] = result.diagnostics.as_slice() else {
            return Err("expected one code loss".into());
        };
        assert_eq!(
            loss.code,
            RecordCode::Known(DiagnosticCode::FieldUnspellable)
        );
        assert_eq!(loss.path.as_deref(), Some("/children/0/children/0/value"));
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

#[test]
fn a_joined_blank_line_does_not_shift_sibling_repairs() -> Result<(), Box<dyn std::error::Error>> {
    let result = import_document(
        "<p><code>a\n\nb</code></p><p><code>x\n%% bad\ny</code></p>",
        HtmlImportOptions::default(),
    )?;
    assert_eq!(result.source, "`a  b`\n\n`x %% bad\ny`\n");
    assert_eq!(result.diagnostics.len(), 2);
    Ok(())
}

#[test]
fn long_continuations_keep_the_safe_suffix() -> Result<(), Box<dyn std::error::Error>> {
    let html = format!(
        "<p><code>first{}\nend</code></p>",
        "\nsafe\n indent".repeat(64)
    );
    let result = import_document(&html, HtmlImportOptions::default())?;
    assert!(result.source.ends_with("\nend`\n"));
    Ok(())
}
