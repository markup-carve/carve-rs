//! carve-rs#5193: an admonition keeps an authored accessible name; only the derived ones are dropped (C2-M-101, carve#1500).
use carve::api::{self, ImportOptions, RenderOptions};

fn import(html: &str) -> String {
    let got = api::import_document(html, &ImportOptions::default()).unwrap();
    assert!(got.diagnostics.is_empty(), "{:?}", got.diagnostics);
    got.source
}

#[test]
fn a_titled_admonition_keeps_its_authored_label() {
    let source = import(
        "<aside class=\"admonition note\" aria-label=\"Mine\"><p class=\"admonition-title\">Careful</p><p>Body</p></aside>",
    );
    assert_eq!(
        source,
        "{aria-label=Mine}\n::: note \"Careful\"\nBody\n:::\n"
    );
    assert_eq!(
        api::render(&source, &RenderOptions::default()).unwrap(),
        "<aside class=\"admonition note\" aria-label=\"Mine\">\n  <p class=\"admonition-title\">Careful</p>\n  <p>Body</p>\n</aside>"
    );
}

#[test]
fn an_untitled_admonition_keeps_authored_names() {
    assert_eq!(
        import("<aside class=\"admonition tip\" aria-label=\"Mine\"><p>B</p></aside>"),
        "{aria-label=Mine}\n::: tip\nB\n:::\n"
    );
    assert_eq!(
        import("<aside class=\"admonition note\" aria-labelledby=\"zz\"><p>B</p></aside>"),
        "{aria-labelledby=zz}\n::: note\nB\n:::\n"
    );
}

#[test]
fn derived_names_stay_omitted() {
    assert_eq!(
        import("<aside class=\"admonition note\" aria-label=\"Note\"><p>B</p></aside>"),
        "::: note\nB\n:::\n"
    );
    assert_eq!(
        import(
            "<aside class=\"admonition note\" aria-labelledby=\"zz\"><p class=\"admonition-title\">C</p><p>B</p></aside>"
        ),
        "::: note \"C\"\nB\n:::\n"
    );
}
