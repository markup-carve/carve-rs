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

#[test]
fn comment_breaks_do_not_consume_the_restore_budget() -> Result<(), Box<dyn std::error::Error>> {
    let html = "<p><code>first\nsafe\n%% bad</code></p>".repeat(70);
    let imported = import_document(&html, HtmlImportOptions::default())?;
    assert_eq!(imported.source.matches("`first\nsafe %% bad`").count(), 70);
    Ok(())
}

#[test]
fn djot_uses_the_same_code_repair_before_assessment() -> Result<(), Box<dyn std::error::Error>> {
    let imported = import_document(
        "`\n%% not a comment\n`",
        carve::api::DjotImportOptions::default(),
    )?;
    assert_eq!(imported.source, "` %% not a comment\n`\n");
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|d| d.code == "field-unspellable")
    );
    Ok(())
}

#[test]
fn comment_breaks_leave_readable_ordered_markers_intact() -> Result<(), Box<dyn std::error::Error>>
{
    let html = "<p><code>a\n1. y\n%% bad</code></p>".repeat(70);
    let imported = import_document(&html, HtmlImportOptions::default())?;
    assert_eq!(imported.source.matches("`a\n1. y %% bad`").count(), 70);
    assert_eq!(imported.diagnostics.len(), 70);
    Ok(())
}

#[test]
fn comment_runs_leave_a_readable_prefix_intact() -> Result<(), Box<dyn std::error::Error>> {
    for count in [43, 64, 128] {
        let html = format!("<p><code>a\nsafe{}</code></p>", "\n%% bad".repeat(count));
        let imported = import_document(&html, HtmlImportOptions::default())?;
        assert!(imported.source.starts_with("`a\nsafe %% bad"));
    }
    Ok(())
}
