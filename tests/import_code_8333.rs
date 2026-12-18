//! C2-M-022 and C2-W-016 keep the imported code and repair only unreadable breaks.
use carve::api::{HtmlImportOptions, import_document};

#[test]
fn comment_line_in_code() -> Result<(), Box<dyn std::error::Error>> {
    for ending in ["\r", "\n", "\r\n"] {
        let html = format!("<p><code>{ending}%% not a comment{ending}</code>{ending}</p>");
        let imported = import_document(&html, HtmlImportOptions::default())?;
        assert_eq!(imported.source, "` %% not a comment\n`\n");
        let mut losses = imported
            .diagnostics
            .iter()
            .filter(|d| d.code != "import-whitespace-normalized");
        let loss = losses.next().ok_or("missing loss")?;
        assert_eq!(loss.code, "field-unspellable");
        assert_eq!(loss.path.as_deref(), Some("/children/0/children/0/value"));
        assert!(losses.next().is_none());
    }
    Ok(())
}
