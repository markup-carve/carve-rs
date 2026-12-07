//! The 0.1 Markdown dialect switches of Markdown and GFM import (carve-rs#5580, #5581).
use carve::api::{self, Error, ImportOptions};
use serde_json::json;

fn import(source: &str, options: &serde_json::Value) -> Result<String, Error> {
    let options = ImportOptions::from_json(Some(options))?;
    api::import_document(source, &options).map(|imported| imported.source)
}

#[test]
fn switches_read_their_constructs_when_on() -> Result<(), Error> {
    let on = json!({"from": "gfm", "highlight": true, "superscript": true,
        "inlineFootnotes": true, "attributes": true, "fencedDivs": true});
    assert_eq!(
        import("a ==b== x^2^ ^[n] [s]{.c}\n", &on)?,
        "a {=b=} x{^2^} ^[n] [s]{.c}\n"
    );
    assert_eq!(import("::: note\nhi\n:::\n", &on)?, "::: note\nhi\n:::\n");
    let off = json!({"from": "gfm"});
    assert_eq!(import("a ==b== ^[n]\n", &off)?, "a ==b== ^\\[n]\n");
    Ok(())
}

#[test]
fn abbreviations_default_by_format() -> Result<(), Error> {
    let source = "*[HTML]: HyperText\n\nHTML here\n";
    let gfm_off = import(source, &json!({"from": "gfm", "abbreviations": false}))?;
    let markdown_on = import(source, &json!({"from": "markdown", "abbreviations": true}))?;
    assert!(gfm_off.starts_with("\\*[HTML]"), "{gfm_off}");
    assert!(
        markdown_on.starts_with("*[HTML]: HyperText"),
        "{markdown_on}"
    );
    Ok(())
}

#[test]
fn switches_are_markdown_and_gfm_only() {
    for from in ["html", "djot", "bbcode"] {
        let refused = import("x", &json!({"from": from, "highlight": true}));
        assert!(
            matches!(refused, Err(Error::Option { .. })),
            "{from}: {refused:?}"
        );
    }
    let wrong = import("x", &json!({"from": "gfm", "attributes": "yes"}));
    assert!(matches!(wrong, Err(Error::Option { .. })), "{wrong:?}");
}
