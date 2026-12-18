use carve::api::{DiagnosticCode, HtmlImportOptions, RecordCode, import_document};

#[test]
fn stanza_math_keeps_its_container_and_reports_the_span() -> Result<(), Box<dyn std::error::Error>>
{
    for (html, source, path) in [
        (
            "<blockquote><div class=\"line-block\" data-carve-line-block=\"\"><p><em><span class=\"math inline\">\\(c\nd\\)</span></em></p></div></blockquote>",
            "> ::: |\n> /$`c\n> d`/\n> :::\n",
            "/children/0/children/0/children/0/children/0/children/0",
        ),
        (
            "<blockquote><ul><li><div class=\"line-block\" data-carve-line-block=\"\"><p><em><span class=\"math inline\">\\(a\n\nb\\)</span></em></p></div></li></ul></blockquote>",
            "> - ::: |\n>   /$`a\n>\n>   b`/\n>   :::\n",
            "/children/0/children/0/children/0/children/0/children/0/children/0/children/0",
        ),
    ] {
        let result = import_document(html, HtmlImportOptions::default())?;
        assert_eq!(result.source, source);
        let [loss] = result.diagnostics.as_slice() else {
            return Err("expected one stanza loss".into());
        };
        assert_eq!(
            loss.code,
            RecordCode::Known(DiagnosticCode::StructureUnspellable)
        );
        assert_eq!(loss.path.as_deref(), Some(path));
    }
    Ok(())
}
