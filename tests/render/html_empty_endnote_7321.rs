//! C2-M-063: an endnote left without blocks imports as the spellable
//! paragraph of `[^key]: {%%}`.

use carve::api::{self, ImportOptions};

fn imported(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    (
        result.source,
        result
            .diagnostics
            .into_iter()
            .map(|d| d.code.to_string())
            .collect(),
    )
}

#[test]
fn rendered_empty_note_reaches_a_fixed_point() {
    for (input, expected) in [
        ("a[^1]\n\n[^1]: %% n\n", "a[^1]\n\n[^1]: {%%}\n"),
        ("x ^[]\n", "x [^1]\n\n[^1]: {%%}\n"),
        ("- a[^1]\n\n[^1]: %% n\n", "- a[^1]\n\n[^1]: {%%}\n"),
    ] {
        let html = carve::render(input, &carve::RenderOptions::default());
        let (source, codes) = imported(&html);
        assert_eq!(source, expected, "{input:?}");
        assert!(codes.is_empty(), "{input:?}: {codes:?}");
        assert_eq!(
            carve::render(&source, &carve::RenderOptions::default()),
            html
        );
        assert_eq!(
            imported(&carve::render(&source, &carve::RenderOptions::default())).0,
            source
        );
    }
}

#[test]
fn bare_and_backlink_only_endnotes_keep_a_spelling() {
    for body in [
        "",
        "<p></p>",
        "<p><a role=\"doc-backlink\" href=\"#fnref1\">↩︎</a></p>",
    ] {
        let html = format!(
            "<p>a<a role=\"doc-noteref\" href=\"#fn1\">1</a></p>\
             <section role=\"doc-endnotes\"><ol><li id=\"fn1\">{body}</li></ol></section>"
        );
        assert_eq!(
            imported(&html),
            ("a[^1]\n\n[^1]: {%%}\n".into(), vec![]),
            "{body}"
        );
    }
}

#[test]
fn nonempty_note_stays_as_it_was() {
    let input = "a[^1]\n\n[^1]: n\n";
    let html = carve::render(input, &carve::RenderOptions::default());
    assert_eq!(imported(&html), (input.into(), vec![]));
}
