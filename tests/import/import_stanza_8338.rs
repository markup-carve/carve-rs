use carve::api::{DiagnosticCode, HtmlImportOptions, RecordCode, import_document};

#[test]
fn stanza_continuations_keep_their_container() -> Result<(), Box<dyn std::error::Error>> {
    for (html, source, path) in [
        (
            "<blockquote><div class=\"line-block\" data-carve-line-block=\"\"><p><code>a\n%% c\nb</code></p></div></blockquote>",
            "> ::: |\n> `a\n> %% c\n> b`\n> :::\n",
            "/children/0/children/0/children/0/children/0",
        ),
        (
            "<ul><li><div class=\"line-block\" data-carve-line-block=\"\"><p><code>a\n%% c\nb</code></p></div></li></ul>",
            "- ::: |\n  `a\n  %% c\n  b`\n  :::\n",
            "/children/0/children/0/children/0/children/0/children/0",
        ),
        (
            "<blockquote><ul><li><div class=\"line-block\" data-carve-line-block=\"\"><p><code>a\n\nb</code></p></div></li></ul></blockquote>",
            "> - ::: |\n>   `a  b`\n>   :::\n",
            "/children/0/children/0/children/0/children/0/children/0/children/0/value",
        ),
    ] {
        let result = import_document(html, HtmlImportOptions::default())?;
        assert_eq!(result.source, source);
        let [loss] = result.diagnostics.as_slice() else {
            return Err("expected one stanza loss".into());
        };
        let code = if path.ends_with("/value") {
            DiagnosticCode::FieldUnspellable
        } else {
            DiagnosticCode::StructureUnspellable
        };
        assert_eq!(loss.code, RecordCode::Known(code));
        assert_eq!(loss.path.as_deref(), Some(path));
    }
    Ok(())
}
