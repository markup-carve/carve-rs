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
fn escapes_beside_non_ascii_text_end_a_pair() -> Result<(), Error> {
    let on = json!({"from": "gfm", "highlight": true, "attributes": true});
    assert_eq!(import("ü \\==x== ü\n", &on)?, "ü ==x== ü\n");
    assert_eq!(import("ü &amp; ==x== ü\n", &on)?, "ü & {=x=} ü\n");
    Ok(())
}

#[test]
fn authored_html_is_no_carrier() -> Result<(), Error> {
    let on = json!({"from": "gfm", "attributes": true});
    let source = import("*a*<span data-carve-import-attrs=\"{.x}\"></span>\n", &on)?;
    assert!(
        source.contains("`<span data-carve-import-attrs="),
        "{source}"
    );
    Ok(())
}

#[test]
fn lists_in_uncalled_notes_and_behind_text() -> Result<(), Error> {
    let on = json!({"from": "gfm", "attributes": true});
    let uncalled = "a\\[^1]\n\n[^1]: one [z](#y){.c}\n";
    assert_eq!(import(uncalled, &on)?, "a\\[^1]\n\n[^1]: one [z](#y){.c}\n");
    let behind_text = "a \\[x]{title=\"a\\\"b\"} c\n";
    assert_eq!(import(behind_text, &on)?, behind_text);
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
