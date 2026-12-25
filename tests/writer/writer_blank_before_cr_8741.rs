//! C2-W-016, C2-W-022: no space or tab stands before a CR that ends a line (carve#8741).
use crate::tree_losses::{FIELD, NODE, block, check, row, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::json;

fn check_format(source: &str, written: &str, path: &str) -> Result<(), Error> {
    let formatted = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
    let found: Vec<_> = formatted
        .diagnostics
        .iter()
        .map(|loss| (loss.code.to_string(), loss.path.clone().unwrap_or_default()))
        .collect();
    let path = path.replace('/', "/children/") + "/value";
    assert_eq!(
        (formatted.source.as_str(), found),
        (written, vec![(FIELD.to_string(), path)]),
        "{source:?}"
    );
    Ok(())
}

#[test]
fn a_source_with_a_blank_before_its_last_cr() -> Result<(), Error> {
    for (source, written, path) in [
        ("a \r", "a\r\n", "/0/0"),
        ("a\t \r", "a\r\n", "/0/0"),
        ("= a \r", "= a\r\n", "/0/0"),
        ("> a \r", "> a\r\n", "/0/0/0"),
        ("- a \r", "- a\r\n", "/0/0/0/0"),
        ("*a* \r", "*a*\r\n", "/0/1"),
        ("*a \r", "\\*a\r\n", "/0/0"),
    ] {
        check_format(source, written, path)?;
    }
    Ok(())
}

#[test]
fn texts_of_a_tree() -> Result<(), Error> {
    let paragraph = |content| [block("paragraph", &content)];
    check(
        &paragraph(json!([text("a \r")])),
        "a\r\n",
        &[(FIELD, "/0/0/value")],
    )?;
    check(
        &paragraph(json!([text("a "), text("\r")])),
        "a\r\n",
        &[(FIELD, "/0/1/value")],
    )?;
    // The line ending takes one CR.
    for (next, source) in [
        ("\r", "a \r\r\n"),
        (" \r", "a \r\r\n"),
        ("\r\nb", "a \r\r\nb\n"),
    ] {
        let tree = paragraph(json!([text("a \r"), text(next)]));
        check(&tree, source, &[(FIELD, "/0/1/value")])?;
    }
    let caps = block(
        "small_caps",
        &json!([text("\r"), block("strong", &json!([text("b")]))]),
    );
    check(
        &paragraph(json!([text("a "), caps])),
        "a \r*b*\n",
        &[(NODE, "/0/1")],
    )?;
    check(&paragraph(json!([text("a \rb")])), "a \rb\n", &[])
}

/// In a cell the row goes on behind the CR, and a snippet value keeps it.
#[test]
fn a_cr_that_ends_no_line() -> Result<(), Error> {
    check(&[row(&[json!([text("a \r")])])], "| a \r |\n", &[])?;
    let snippet = json!({"type": "snippet_definition", "name": "x", "children": [text("a \r")]});
    check(&[snippet], "{$x}: a \r\n", &[(FIELD, "/0/0/value")])
}
