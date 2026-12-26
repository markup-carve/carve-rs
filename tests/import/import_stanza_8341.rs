use carve::api::{DiagnosticCode, HtmlImportOptions, RecordCode, import_document};

#[test]
fn stanza_math_keeps_its_container_and_reports_the_emphasis_and_the_span()
-> Result<(), Box<dyn std::error::Error>> {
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
        // The emphasis is lost with the span (carve#8855).
        let emphasis = path.strip_suffix("/children/0");
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .map(|loss| loss.path.as_deref())
            .collect();
        assert_eq!(paths, [emphasis, Some(path)]);
        assert!(
            result
                .diagnostics
                .iter()
                .all(|loss| loss.code == RecordCode::Known(DiagnosticCode::StructureUnspellable))
        );
    }
    Ok(())
}

#[test]
fn stanza_losses_follow_written_ruby_pairs_and_raw_spans() -> Result<(), Box<dyn std::error::Error>>
{
    for (body, paths) in [
        (
            "<ruby><code>x\ny</code><rt>z</rt></ruby>",
            ["", "/children/0", "/children/0/pairs/0/base/0"],
        ),
        (
            "<span data-carve-raw=\"tex\">x\ny</span> <code>c\nd</code>",
            ["", "/children/0", "/children/2"],
        ),
    ] {
        let html = format!(
            "<div class=\"line-block\" data-carve-line-block=\"\"><p><em>{body}</em></p></div>"
        );
        let mut options = HtmlImportOptions::default();
        options.raw_html = true;
        let result = import_document(&html, options)?;
        assert_eq!(result.diagnostics.len(), paths.len(), "{body}");
        for (loss, suffix) in result.diagnostics.iter().zip(paths) {
            let path = format!("/children/0/children/0/children/0{suffix}");
            assert_eq!(loss.path.as_deref(), Some(path.as_str()));
        }
    }
    Ok(())
}
